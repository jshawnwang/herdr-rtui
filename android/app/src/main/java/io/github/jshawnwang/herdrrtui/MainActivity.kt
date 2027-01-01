package io.github.jshawnwang.herdrrtui

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Rect
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.text.InputType
import android.view.WindowInsets
import android.util.Log
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import com.termux.terminal.TerminalOutput
import com.termux.terminal.TerminalSession
import com.termux.terminal.TerminalSessionClient
import com.termux.view.TerminalView
import com.termux.view.TerminalViewClient
import java.io.File
import java.nio.file.Files

/**
 * herdr-rtui for Android: a thin modern layer around the same
 * herdr-rtui. This activity owns touch, keyboard, tabs and theme only;
 * spaces/status/mods stay in herdr-rtui itself. Slice 1 proves the
 * shell: BusyBox ash in a PTY, extra keys, sticky modifiers, Ctrl-B
 * shortcut panel, composer. Slice 2 (#309) bundles a local hc
 * (herdr-core, libhc.so) and auto-starts it with a BusyBox ash shell
 * terminal on launch. Slice 3: the app runs herdr-rtui itself — the
 * default/front-door tab is a herdr-rtui session in this terminal
 * surface, live against the bundled local hc; Shell stays a tab.
 * If hc or rtui cannot start, the reason is shown in the status chip
 * and the rtui session falls back to a shell — never a silent demo
 * or a placeholder presented as live. Inbox stays a labelled
 * placeholder until a later slice wires it to real state.
 */
class MainActivity : Activity(), TerminalSessionClient, TerminalViewClient {

    private val bg = Color.parseColor("#0B0E14")
    private val surface = Color.parseColor("#12161F")
    private val fg = Color.parseColor("#D6DEEB")
    private val muted = Color.parseColor("#7A8699")
    private val accent = Color.parseColor("#7EE787")

    private lateinit var homeDir: File
    private lateinit var appletDir: File
    private lateinit var nativeDir: File
    private lateinit var runtimeDir: File
    private lateinit var socketFile: File
    private var busybox: File? = null
    private var herdrRtui: File? = null
    private var hc: File? = null
    // Shown in the status chip; hc start is async, result lands here.
    @Volatile private var hcStatus: String = "hc: starting…"

    private lateinit var terminalView: TerminalView
    private lateinit var progressBar: ProgressBar
    // Ghostty terminal callbacks (refs #575): shell pid + cwd per
    // session, kept for status/debug; notification ids increase.
    private val sessionPids = mutableMapOf<TerminalSession, Int>()
    private val sessionCwds = mutableMapOf<TerminalSession, String?>()
    private var nextNotificationId = 5750
    private lateinit var statusChip: TextView
    private lateinit var headerRow: LinearLayout
    private lateinit var sessionRow: LinearLayout
    private lateinit var panelRow: HorizontalScrollView
    private lateinit var composerRow: LinearLayout
    private lateinit var composerInput: EditText
    private lateinit var inboxView: View
    private lateinit var shellView: View
    // Session indices: 0 = herdr-rtui (front door), 1 = shell.
    private var rtuiSession = -1
    private var shellSession = -1
    private val tabButtons = mutableListOf<Button>()

    private val sessions = mutableListOf<TerminalSession>()
    private val sessionNames = mutableListOf<String>()
    private var currentSession = -1
    private var textSizePx = 36

    // Modifier state: tap = arm for next key, double-tap = lock.
    private var ctrlArmed = false
    private var ctrlLocked = false
    private var altArmed = false
    private var altLocked = false
    private var lastCtrlTap = 0L
    private var lastAltTap = 0L
    private lateinit var ctrlButton: Button
    private lateinit var altButton: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        bootstrapFiles()
        val rootView = buildLayout()
        setContentView(rootView)
        // Keyboard resize fallback (targetSdk 35 edge-to-edge can ignore
        // adjustResize): visible-frame height diff = keyboard height.
        rootView.viewTreeObserver.addOnGlobalLayoutListener {
            val frame = Rect()
            rootView.getWindowVisibleDisplayFrame(frame)
            val screenH = rootView.rootView.height
            val keyboardH = (screenH - frame.bottom).coerceAtLeast(0)
            val pad = if (keyboardH > screenH / 6) keyboardH else 0
            if (rootView.paddingBottom != pad) {
                // Preserve top status-bar inset from the insets listener.
                rootView.setPadding(
                    rootView.paddingLeft, rootView.paddingTop,
                    rootView.paddingRight, pad
                )
            }
        }
        startLocalHc()
        // Front door: herdr-rtui live against local hc. Its session
        // waits for the hc socket, then execs rtui (shell fallback
        // with the reason if either fails). Shell stays a tab.
        rtuiSession = newRtuiSession()
        shellSession = newSession()
        selectTab(1) // herdr-rtui first; Brain is tab 0.
        handleDeepLink(intent)
        // No notification permission prompt at launch: it is asked
        // on demand when the first desktop notification arrives
        // (see onDesktopNotification).
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleDeepLink(intent)
    }

    // Deep links (refs #829): herdr://approve?id= / ask / pane /
    // brain. Id only, never a token; approve needs in-app confirm;
    // expired/unknown is a named error, never silent success.
    private fun handleDeepLink(intent: Intent?) {
        val uri = intent?.data ?: return
        if (uri.scheme != "herdr") return
        val id = uri.getQueryParameter("id")?.trim().orEmpty()
        when (uri.host) {
            "brain" -> selectTab(0)
            "pane", "ask" -> {
                if (id.isEmpty()) showDeepLinkError("deep link ${uri.host}: missing id (expired/unknown)")
                else { selectTab(1); showDeepLinkError("${uri.host} $id: open in herdr-rtui tab (brain panels loopback-only v1)") }
            }
            "approve" -> {
                if (id.isEmpty()) { showDeepLinkError("approve: missing id (expired/unknown)"); return }
                AlertDialog.Builder(this)
                    .setTitle("Approve?")
                    .setMessage("Approve request $id? Id only, no token in link.")
                    .setPositiveButton("Approve") { _, _ ->
                        showDeepLinkError("approve $id: callback unavailable (brain web loopback-only v1) — not approved")
                    }
                    .setNegativeButton("Cancel", null)
                    .show()
            }
            else -> showDeepLinkError("deep link unknown host: ${uri.host}")
        }
    }

    private fun showDeepLinkError(message: String) {
        if (::statusChip.isInitialized) statusChip.text = message
        if (::headerRow.isInitialized) headerRow.visibility = View.VISIBLE
    }

    override fun onDestroy() {
        sessions.forEach { runCatching { it.finishIfRunning() } }
        super.onDestroy()
    }

    // ---- bootstrap: HOME, applet symlinks, profile ---------------------

    private fun bootstrapFiles() {
        homeDir = File(filesDir, "home").apply { mkdirs() }
        File(homeDir, "bin").mkdirs()
        appletDir = File(filesDir, "applets").apply { mkdirs() }
        nativeDir = File(applicationInfo.nativeLibraryDir)
        // hc state/socket live in app-private storage. The socket path
        // stays short (Unix socket paths cap around 108 chars).
        runtimeDir = File(filesDir, "run").apply { mkdirs() }
        socketFile = File(runtimeDir, "default.sock")
        busybox = File(nativeDir, "libbusybox.so").takeIf { it.exists() }
        herdrRtui = File(nativeDir, "libherdr-rtui.so").takeIf { it.exists() }
        hc = File(nativeDir, "libhc.so").takeIf { it.exists() }
        if (hc == null) hcStatus = "hc: not bundled in this build"

        // BusyBox applet dispatch by argv0: one symlink per applet name,
        // pointing at the bundled binary in nativeLibraryDir (exec-allowed).
        busybox?.let { bb ->
            for (applet in APPLETS) {
                val link = File(appletDir, applet)
                runCatching {
                    if (Files.isSymbolicLink(link.toPath()) || link.exists()) link.delete()
                    Files.createSymbolicLink(link.toPath(), bb.toPath())
                }
            }
        }
        // herdr-rtui on PATH the same way, when CI bundled it.
        herdrRtui?.let { rtui ->
            val link = File(appletDir, "herdr-rtui")
            runCatching {
                if (Files.isSymbolicLink(link.toPath()) || link.exists()) link.delete()
                Files.createSymbolicLink(link.toPath(), rtui.toPath())
            }
        }
        // hc on PATH under both names rtui discovery looks for.
        hc?.let { core ->
            for (name in listOf("hc", "herdr-core")) {
                val link = File(appletDir, name)
                runCatching {
                    if (Files.isSymbolicLink(link.toPath()) || link.exists()) link.delete()
                    Files.createSymbolicLink(link.toPath(), core.toPath())
                }
            }
        }
        writeHcConfig()
        writeRtuiConfig()

        // Managed profile, rewritten each launch; user edits go in ~/.profile.
        File(homeDir, ".profile.herdr").writeText(
            """
            # Managed by herdr-rtui Android layer. Edit ~/.profile instead.
            PS1='~ ${'$'} '
            export TERM=xterm-256color
            alias ll='ls -la'
            [ -f ~/.profile ] && . ~/.profile
            """.trimIndent() + "\n"
        )
    }

    private fun shellEnv(): Array<String> {
        val path = listOf(
            File(homeDir, "bin").absolutePath,
            appletDir.absolutePath,
            "/system/bin",
            "/system/xbin"
        ).joinToString(":")
        val env = mutableListOf(
            "HOME=${homeDir.absolutePath}",
            "PATH=$path",
            "TERM=xterm-256color",
            "LANG=C.UTF-8",
            "ENV=${File(homeDir, ".profile.herdr").absolutePath}",
            "HERDR_NATIVE_DIR=${nativeDir.absolutePath}",
            "TMPDIR=${cacheDir.absolutePath}",
            // The applet symlink name is what BusyBox dispatches on,
            // and what rtui passes to `hc run --bg --name shell $SHELL`.
            "SHELL=${shellPath()}",
            // Local hc: explicit binary + socket, state/config in HOME.
            // rtui discovery honors $HC_BIN/$HC_SOCKET first, so the
            // bundled core is found without any settings file.
            "HC_SOCKET=${socketFile.absolutePath}",
            "HC_SESSION=default",
            "XDG_RUNTIME_DIR=${runtimeDir.absolutePath}",
            "XDG_STATE_HOME=${File(homeDir, ".local/state").absolutePath}",
            "XDG_CONFIG_HOME=${File(homeDir, ".config").absolutePath}"
        )
        hc?.let { env.add("HC_BIN=${it.absolutePath}") }
        return env.toTypedArray()
    }

    private fun shellPath(): String =
        if (busybox != null) File(appletDir, "sh").absolutePath
        else "/system/bin/sh"

    /**
     * Managed hc config, first write only (or while it still carries
     * our marker): point hc's shell at BusyBox ash, since Android has
     * no /bin/sh for hc to spawn. A user-edited config.toml (marker
     * removed) is left alone.
     */
    private fun writeHcConfig() {
        val configDir = File(homeDir, ".config/herdr-core").apply { mkdirs() }
        val config = File(configDir, "config.toml")
        val marker = "# Managed by herdr-rtui Android layer"
        val existing = runCatching { config.readText() }.getOrNull()
        if (existing != null && !existing.contains(marker)) return
        val shell = shellPath().replace("\\", "\\\\").replace("\"", "\\\"")
        runCatching {
            config.writeText(
                "$marker. Remove this line to own this file.\n" +
                    "shell = [\"$shell\"]\n"
            )
        }
    }

    /**
     * Managed Android layout profile for herdr-rtui, first write
     * only (or while it still carries our marker): portrait
     * single-pane full-width — sidebar starts hidden as a drawer
     * (`prefix+b` / status-bar ◀ toggles it), compact click bar,
     * accordion space fold. Same binary/config/mods; a user-edited
     * settings.json (marker removed) is left alone. Responsive
     * auto|android|desktop selection inside rtui is a follow-up.
     */
    private fun writeRtuiConfig() {
        val configDir = File(homeDir, ".config/herdr-rtui").apply { mkdirs() }
        val config = File(configDir, "settings.json")
        val marker = "herdr-rtui Android layer"
        val existing = runCatching { config.readText() }.getOrNull()
        if (existing != null && !existing.contains(marker)) return
        runCatching {
            config.writeText(
                "{\n" +
                    "  \"_comment\": \"Managed by $marker: Android layout profile. " +
                    "Remove this line to own this file.\",\n" +
                    "  \"show_sidebar\": false,\n" +
                    "  \"click_bar\": \"compact\",\n" +
                    "  \"space_fold\": \"accordion\"\n" +
                    "}\n"
            )
        }
    }

    private fun runHc(args: List<String>): Pair<Boolean, String> {
        val core = hc ?: return false to "hc binary not bundled"
        return try {
            // Output to a file, not a pipe: `server start` daemonizes,
            // and a daemon inheriting a pipe would keep readText()
            // blocked past the timeout below.
            val outFile = File(cacheDir, "hc-out.txt")
            val builder = ProcessBuilder(listOf(core.absolutePath) + args)
                .directory(homeDir)
                .redirectErrorStream(true)
                .redirectOutput(outFile)
            val env = builder.environment()
            env.clear()
            for (entry in shellEnv()) {
                val eq = entry.indexOf('=')
                if (eq > 0) env[entry.substring(0, eq)] = entry.substring(eq + 1)
            }
            val process = builder.start()
            val finished = process.waitFor(15, java.util.concurrent.TimeUnit.SECONDS)
            if (!finished) {
                process.destroyForcibly()
                false to "hc ${args.firstOrNull()} timed out"
            } else {
                val output = runCatching { outFile.readText() }.getOrDefault("")
                (process.exitValue() == 0) to output.trim()
            }
        } catch (e: Exception) {
            false to "could not run hc: ${e.message}"
        }
    }

    /**
     * Auto-start the local core with a BusyBox ash shell terminal, so
     * herdr-rtui connects live on first run. Idempotent: `server
     * start` on a running core is a no-op, and a shell terminal is
     * only added when none is live. Failure is visible (status chip
     * + ~/hc-status.txt), never a silent demo.
     */
    private fun startLocalHc() {
        if (hc == null) {
            recordHcStatus("hc: not bundled in this build — no local core")
            return
        }
        Thread {
            val (started, startOut) = runHc(listOf("server", "start"))
            if (!started) {
                recordHcStatus("hc: FAILED to start — ${startOut.lineSequence().firstOrNull() ?: "unknown error"}")
                return@Thread
            }
            val (listed, listOut) = runHc(listOf("ls"))
            if (listed && !listOut.contains("\"state\":\"live\"")) {
                val (ran, runOut) = runHc(
                    listOf("run", "--bg", "--name", "shell", shellPath())
                )
                if (!ran) {
                    recordHcStatus("hc: core up, shell FAILED — ${runOut.lineSequence().firstOrNull() ?: "unknown error"}")
                    return@Thread
                }
            }
            recordHcStatus("hc: live · socket ${socketFile.absolutePath}")
        }.apply { isDaemon = true }.start()
    }

    private fun recordHcStatus(status: String) {
        hcStatus = status
        runCatching { File(homeDir, "hc-status.txt").writeText(status + "\n") }
        runOnUiThread { if (::statusChip.isInitialized) updateStatus() }
    }

    private fun newSession(): Int {
        val shellPath = busybox?.absolutePath ?: "/system/bin/sh"
        val session = TerminalSession(
            shellPath,
            homeDir.absolutePath,
            arrayOf("sh", "-i"),
            shellEnv(),
            2000,
            this
        )
        sessions.add(session)
        val shells = sessionNames.count { it.startsWith("shell") }
        sessionNames.add(if (shells == 0) "shell" else "shell ${shells + 1}")
        attachSession(sessions.lastIndex)
        return sessions.lastIndex
    }

    /**
     * The front-door session: wait briefly for the local hc socket
     * (auto-start runs async), then exec the bundled herdr-rtui in
     * this PTY with the same env as the shell (HC_BIN/HC_SOCKET,
     * HOME config/mods). If rtui is not bundled, exits, or hc never
     * appears, print the reason and fall back to an interactive
     * shell in the same session — visible, never silent demo.
     */
    private fun newRtuiSession(): Int {
        val shellPath = busybox?.absolutePath ?: "/system/bin/sh"
        val script = if (herdrRtui != null) {
            "echo 'herdr-rtui: starting local hc…';" +
            " i=0; while [ ! -S \$HC_SOCKET ] && [ \$i -lt 10 ]; do" +
            " sleep 1; i=$(expr \$i + 1); done;" +
            " [ -S \$HC_SOCKET ] || echo 'herdr-rtui: hc socket not up yet, rtui will retry/auto-launch';" +
            " herdr-rtui; rc=\$?;" +
            " echo 'herdr-rtui exited. Shell fallback - type herdr-rtui to retry.';" +
            " [ -f ~/hc-status.txt ] && cat ~/hc-status.txt; exec sh -i"
        } else {
            "echo 'herdr-rtui binary is not bundled in this build.';" +
            " echo 'Shell fallback. See About in the Inbox tab.'; exec sh -i"
        }
        val session = TerminalSession(
            shellPath,
            homeDir.absolutePath,
            arrayOf("sh", "-c", script),
            shellEnv(),
            2000,
            this
        )
        sessions.add(session)
        sessionNames.add("herdr-rtui")
        attachSession(sessions.lastIndex)
        return sessions.lastIndex
    }

    private fun attachSession(index: Int) {
        if (index !in sessions.indices) return
        currentSession = index
        terminalView.attachSession(sessions[index])
        terminalView.requestFocus()
        rebuildSessionChips()
        updateStatus()
    }

    private fun send(text: String) {
        val session = sessions.getOrNull(currentSession) ?: return
        val bytes = text.toByteArray(Charsets.UTF_8)
        session.write(bytes, 0, bytes.size)
    }

    private fun updateStatus() {
        // One line only (space expensive): full socket/status detail
        // stays in ~/hc-status.txt, not on screen.
        statusChip.text = hcStatus.substringBefore(" · socket")
        // Top hidden when healthy; only failure earns screen space.
        if (::headerRow.isInitialized) {
            headerRow.visibility =
                if (hcStatus.contains("live")) View.GONE else View.VISIBLE
        }
    }

    // ---- layout ---------------------------------------------------------

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    private fun button(label: String, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setBackgroundColor(surface)
            typeface = Typeface.MONOSPACE
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(8), dp(2), dp(8), dp(2))
            minHeight = 0
            minimumHeight = 0
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { setMargins(dp(2), dp(2), dp(2), dp(2)) }
            setOnClickListener { onClick() }
        }

    private fun keyRow(keys: List<Pair<String, String>>): HorizontalScrollView {
        val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((label, bytes) in keys) row.addView(button(label) { sendModified(bytes) })
        return HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            addView(row)
        }
    }

    private fun buildLayout(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bg)
            // Keyboard shrinks the terminal (rows recalc + SIGWINCH),
            // never overlays it.
            setOnApplyWindowInsetsListener { v, insets ->
                // targetSdk 35 edge-to-edge: pad for the status bar on
                // top (else first terminal lines draw under it) and the
                // IME at the bottom.
                val top: Int
                val ime: Int
                if (Build.VERSION.SDK_INT >= 30) {
                    top = insets.getInsets(WindowInsets.Type.statusBars()).top
                    ime = insets.getInsets(WindowInsets.Type.ime()).bottom
                } else {
                    @Suppress("DEPRECATION") top = insets.systemWindowInsetTop
                    @Suppress("DEPRECATION") ime = insets.systemWindowInsetBottom
                }
                v.setPadding(0, top, 0, ime)
                insets
            }
        }

        // Header: name + honest status chip.
        headerRow = LinearLayout(this).apply {
            visibility = View.GONE
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(2), dp(8), dp(2))
        }
        statusChip = TextView(this).apply {
            setTextColor(muted)
            textSize = 11f
            typeface = Typeface.MONOSPACE
            maxLines = 1
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        headerRow.addView(statusChip)
        root.addView(headerRow)

        inboxView = buildBrainView()
        shellView = buildShellView()

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f
            )
        }
        for (view in listOf(inboxView, shellView)) {
            view.layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.MATCH_PARENT
            )
            content.addView(view)
        }
        root.addView(content)

        // Bottom tabs.
        val tabs = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        listOf("Inbox", "herdr-rtui", "Shell").forEachIndexed { index, label ->
            val tab = button(label) { selectTab(index) }
            tab.layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            tabButtons.add(tab)
            tabs.addView(tab)
        }
        root.addView(tabs)
        return root
    }


    // Desktop brain over Tailscale (refs #817 slice 2, Tailscale
    // first): local hc adds the desktop as a peer machine; WhoIs
    // allowlist on the peer, never plain TCP/Funnel. LAN token is a
    // later slice. Failure output is shown verbatim, never faked.
    private fun buildBrainView(): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(18), dp(18), dp(18))
        }
        column.addView(TextView(this).apply {
            text = "Brain — desktop over Tailscale"
            setTextColor(fg); textSize = 17f; typeface = Typeface.MONOSPACE
        })
        column.addView(TextView(this).apply {
            text = "Desktop machine runs the brain (QuickJS mods, panels, " +
                "approve). This phone is a face + local hc. Both devices " +
                "on the same tailnet; peer must allowlist this device."
            setTextColor(muted); textSize = 14f; setPadding(0, dp(10), 0, dp(10))
        })
        val hostInput = EditText(this).apply {
            hint = "desktop tailnet host (name or 100.x)"
            setTextColor(fg); setHintTextColor(muted); setBackgroundColor(surface)
            typeface = Typeface.MONOSPACE; isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
        }
        column.addView(hostInput)
        val status = TextView(this).apply {
            setTextColor(muted); textSize = 13f; typeface = Typeface.MONOSPACE
            setPadding(0, dp(10), 0, 0)
        }
        column.addView(button("Connect brain") {
            val host = hostInput.text.toString().trim()
            if (host.isEmpty()) { status.text = "enter the desktop tailnet host first"; return@button }
            status.text = "connecting via local hc…"
            Thread {
                val (ok, out) = runHc(listOf("machine", "add", "--tailscale", host))
                runOnUiThread {
                    status.text = if (ok) {
                        "brain peer added: $host\n$out\nOpen herdr-rtui tab; desktop spaces appear as a machine."
                    } else {
                        "brain connect FAILED (named, not faked):\n$out"
                    }
                }
            }.start()
        })
        column.addView(status)
        // Phase/panels/approve (refs #817): brain web is loopback+
        // token only in v1, so panels over tailnet are named
        // unavailable until the brain exposes a tailnet route.
        // Phase here is real local-hc state, never invented.
        val phase = TextView(this).apply {
            setTextColor(fg); textSize = 14f; typeface = Typeface.MONOSPACE
            setPadding(0, dp(12), 0, 0)
            text = "phase: unknown — tap Refresh"
        }
        column.addView(button("Refresh phase") {
            Thread {
                val (ok, out) = runHc(listOf("ls"))
                val live = out.split("\"state\":\"live\"").size - 1
                val blocked = out.contains("blocked")
                runOnUiThread {
                    phase.text = when {
                        !ok -> "phase: brain-offline / local hc unavailable\n$out"
                        blocked -> "phase: BLOCKED · $live live terminal(s)\npanels/approve: unavailable (brain web loopback-only v1)"
                        live > 0 -> "phase: COMMAND · $live live terminal(s)\npanels/approve: unavailable (brain web loopback-only v1)"
                        else -> "phase: idle · no live terminals\npanels/approve: unavailable (brain web loopback-only v1)"
                    }
                }
            }.start()
        })
        column.addView(phase)
        column.addView(button("Share needs-you") {
            // Staged share-out: user sends, app never auto-sends.
            val text = "herdr needs-you\n" + phase.text + "\nherdr://brain"
            startActivity(Intent.createChooser(
                Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, text)
                }, "Share needs-you"))
        })
        column.addView(TextView(this).apply {
            text = "\n" + aboutText()
            setTextColor(muted); textSize = 12f; setPadding(0, dp(14), 0, 0)
        })
        return ScrollView(this).apply { addView(column) }
    }

    private fun placeholder(title: String, body: String): View {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(18), dp(18), dp(18))
        }
        column.addView(TextView(this).apply {
            text = title
            setTextColor(fg)
            textSize = 17f
            typeface = Typeface.MONOSPACE
        })
        column.addView(TextView(this).apply {
            text = body
            setTextColor(muted)
            textSize = 14f
            setPadding(0, dp(10), 0, 0)
        })
        return ScrollView(this).apply { addView(column) }
    }

    private fun aboutText(): String =
        "About / licences\n" +
            "Android layer for herdr-rtui: same binary, config and mods; " +
            "this app is only the phone-shaped frame.\n" +
            "Terminal emulator/view: Ghostty terminal part " +
            "(terminal-emulator + terminal-view AARs vendored pinned " +
            "from jshawnwang/termux-app-ghostty@787b2498, " +
            "libghostty-vt + Vulkan renderer), Apache-2.0 libraries, " +
            "Ghostty MIT. No Termux app/bootstrap/pkg code. " +
            "See android/README.md.\n" +
            "BusyBox (basic utilities, ash shell): GPL-2.0-only, separate " +
            "binary, never linked into herdr-rtui. Corresponding source: " +
            "the pinned upstream tarball plus android/busybox/ config and " +
            "build script in the herdr-rtui repository; see android/README.md.\n" +
            "herdr-core (hc, bundled as libhc.so): Apache-2.0, unmodified " +
            "official static binary; LICENSE + THIRD-PARTY-NOTICES ship in " +
            "the APK assets under herdr-core/."

    private fun buildShellView(): View {
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        // No session tab layer: rtui owns tabs/panes, Shell is bottom nav.

        // OSC progress reports (refs #575): thin bar above the
        // surface, hidden until a program reports progress.
        progressBar = ProgressBar(
            this, null, android.R.attr.progressBarStyleHorizontal
        ).apply {
            max = 100
            visibility = View.GONE
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(3)
            )
        }
        column.addView(progressBar)

        terminalView = TerminalView(this, null).apply {
            setTerminalViewClient(this@MainActivity)
            setTextSize(textSizePx)
            isFocusable = true
            isFocusableInTouchMode = true
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f
            )
        }
        column.addView(terminalView)

        // Ctrl-B shortcut panel: rtui prefix chords as labelled buttons.
        panelRow = keyRow(
            listOf(
                "New tab" to "c", "Next" to "n", "Prev" to "p", "Zoom" to "z",
                "Close pane" to "x", "Sidebar" to "b", "Mods" to "m",
                "Help" to "?", "Interrupt" to "C-c", "Quit rtui" to "q"
            ).map { (label, key) ->
                label to if (key == "C-c") "\u0003" else "\u0002$key"
            }
        )
        panelRow.visibility = View.GONE
        column.addView(panelRow)

        // Extra keys: one scrollable row.

        val row2 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row2.addView(button("Esc") { sendModified("\u001B") })
        row2.addView(button("Tab") { sendModified("\t") })
        row2.addView(button("↑") { sendModified("\u001B[A") })
        ctrlButton = button("Ctrl") { tapModifier(ctrl = true) }
        altButton = button("Alt") { tapModifier(ctrl = false) }
        row2.addView(ctrlButton)
        row2.addView(altButton)
        for ((label, bytes) in listOf(
            "←" to "\u001B[D", "↓" to "\u001B[B", "→" to "\u001B[C",
            "|" to "|", "~" to "~", "_" to "_", "PgDn" to "\u001B[6~"
        )) row2.addView(button(label) { sendModified(bytes) })
        row2.addView(button("Panel") {
            panelRow.visibility =
                if (panelRow.visibility == View.VISIBLE) View.GONE else View.VISIBLE
        })
        row2.addView(button("Paste") { pasteFromClipboard() })
        row2.addView(button("Compose") {
            composerRow.visibility =
                if (composerRow.visibility == View.VISIBLE) View.GONE else View.VISIBLE
            if (composerRow.visibility == View.VISIBLE) composerInput.requestFocus()
        })
        column.addView(HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            addView(row2)
        })

        // Composer: write a line with the phone keyboard, send it whole.
        // Raw toggle hides it and types straight into the terminal.
        composerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(2), dp(8), dp(2))
            visibility = View.GONE
        }
        composerInput = EditText(this).apply {
            hint = "Compose message…"
            setTextColor(fg)
            setHintTextColor(muted)
            setBackgroundColor(surface)
            typeface = Typeface.MONOSPACE
            imeOptions = EditorInfo.IME_ACTION_SEND
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            setOnEditorActionListener { _, actionId, _ ->
                if (actionId == EditorInfo.IME_ACTION_SEND) {
                    sendComposer()
                    true
                } else false
            }
        }
        composerRow.addView(composerInput)
        composerRow.addView(button("Send") { sendComposer() })
        composerRow.addView(button("Raw") {
            composerRow.visibility = View.GONE
            terminalView.requestFocus()
            showKeyboard()
        })
        column.addView(composerRow)
        return column
    }

    private fun rebuildSessionChips() {
        if (!::sessionRow.isInitialized) return
        sessionRow.removeAllViews()
        sessionNames.forEachIndexed { index, name ->
            val chip = button(name) { attachSession(index) }
            if (index == currentSession) {
                chip.setBackgroundColor(accent)
                chip.setTextColor(bg)
            }
            sessionRow.addView(chip)
        }
    }

    private fun selectTab(index: Int) {
        // Inbox is a labelled placeholder; herdr-rtui and Shell share
        // the one terminal surface (extra keys, Ctrl-B panel and
        // composer work with both), attaching their own session.
        inboxView.visibility = if (index == 0) View.VISIBLE else View.GONE
        shellView.visibility = if (index == 0) View.GONE else View.VISIBLE
        tabButtons.forEachIndexed { i, tab ->
            tab.setTextColor(if (i == index) accent else muted)
        }
        when (index) {
            1 -> if (rtuiSession >= 0) attachSession(rtuiSession)
            2 -> if (shellSession >= 0) attachSession(shellSession)
        }
        if (index != 0) terminalView.requestFocus()
    }

    // ---- input ----------------------------------------------------------

    private fun tapModifier(ctrl: Boolean) {
        val now = System.currentTimeMillis()
        if (ctrl) {
            if (now - lastCtrlTap < 400) {
                ctrlLocked = !ctrlLocked
                ctrlArmed = ctrlLocked
            } else {
                ctrlArmed = !ctrlArmed
                if (!ctrlArmed) ctrlLocked = false
            }
            lastCtrlTap = now
        } else {
            if (now - lastAltTap < 400) {
                altLocked = !altLocked
                altArmed = altLocked
            } else {
                altArmed = !altArmed
                if (!altArmed) altLocked = false
            }
            lastAltTap = now
        }
        refreshModifierButtons()
    }

    private fun refreshModifierButtons() {
        ctrlButton.setBackgroundColor(if (ctrlArmed) accent else surface)
        ctrlButton.setTextColor(if (ctrlArmed) bg else fg)
        ctrlButton.text = if (ctrlLocked) "Ctrl🔒" else "Ctrl"
        altButton.setBackgroundColor(if (altArmed) accent else surface)
        altButton.setTextColor(if (altArmed) bg else fg)
        altButton.text = if (altLocked) "Alt🔒" else "Alt"
    }

    private fun consumeModifiers() {
        if (!ctrlLocked) ctrlArmed = false
        if (!altLocked) altArmed = false
        refreshModifierButtons()
    }

    /** Send extra-key bytes, applying armed Ctrl/Alt to single characters. */
    private fun sendModified(bytes: String) {
        var out = bytes
        if (bytes.length == 1) {
            val c = bytes[0]
            if (ctrlArmed && c.isLetter()) {
                out = (c.uppercaseChar().code and 0x1F).toChar().toString()
            }
            if (altArmed) out = "\u001B$out"
        }
        send(out)
        consumeModifiers()
        terminalView.requestFocus()
    }

    private fun sendComposer() {
        val line = composerInput.text.toString()
        composerInput.text.clear()
        send(line + "\r")
        terminalView.requestFocus()
    }

    private fun pasteFromClipboard() {
        val clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        val text = clipboard.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString()
        if (!text.isNullOrEmpty()) send(text)
        terminalView.requestFocus()
    }

    private fun showKeyboard() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        imm.showSoftInput(terminalView, InputMethodManager.SHOW_IMPLICIT)
    }

    // ---- TerminalViewClient --------------------------------------------

    override fun onScale(scale: Float): Float {
        if (scale < 0.9f || scale > 1.1f) {
            textSizePx = (textSizePx * if (scale > 1f) 1.1f else 0.9f)
                .toInt().coerceIn(18, 72)
            terminalView.setTextSize(textSizePx)
            return 1f
        }
        return scale
    }

    override fun onSingleTapUp(e: MotionEvent) {
        terminalView.requestFocus()
        showKeyboard()
    }

    override fun shouldBackButtonBeMappedToEscape(): Boolean = false
    override fun shouldEnforceCharBasedInput(): Boolean = true
    // Fork default (enable-ime-input=true): advertise a normal text
    // editor so keyboards keep IME composition + candidates, which
    // zh-TW input needs. Takes precedence over char-based input in
    // TerminalView.onCreateInputConnection. Device UNVERIFIED.
    override fun shouldUseImeInput(): Boolean = true
    override fun shouldUseCtrlSpaceWorkaround(): Boolean = false
    override fun isTerminalViewSelected(): Boolean = true
    override fun copyModeChanged(copyMode: Boolean) {}

    override fun onKeyDown(keyCode: Int, e: KeyEvent, session: TerminalSession): Boolean = false
    override fun onKeyUp(keyCode: Int, e: KeyEvent): Boolean = false
    override fun onLongPress(event: MotionEvent): Boolean = false

    override fun readControlKey(): Boolean = ctrlArmed
    override fun readAltKey(): Boolean = altArmed
    override fun readShiftKey(): Boolean = false
    override fun readFnKey(): Boolean = false

    override fun onCodePoint(codePoint: Int, ctrlDown: Boolean, session: TerminalSession): Boolean {
        if (!ctrlArmed && !altArmed) return false
        var out = String(Character.toChars(codePoint))
        if (ctrlArmed && codePoint in 32..126) {
            out = (Character.toUpperCase(codePoint) and 0x1F).toChar().toString()
        }
        if (altArmed) out = "\u001B$out"
        send(out)
        consumeModifiers()
        return true
    }

    override fun onEmulatorSet() {}

    // ---- TerminalSessionClient ------------------------------------------

    override fun onTextChanged(changedSession: TerminalSession) {
        runOnUiThread { terminalView.onScreenUpdated() }
    }

    override fun onTitleChanged(changedSession: TerminalSession) {
        runOnUiThread { updateStatus() }
    }

    // ---- Ghostty terminal callbacks (refs #575) -------------------------
    // Semantics follow the fork's app client; only the terminal part
    // is taken, so these land on this layer's own UI/clipboard.

    override fun onWorkingDirectoryChanged(
        session: TerminalSession, workingDirectory: String?
    ) {
        // Also consumed lazily via TerminalSession.getCwd() in the
        // fork; kept here for status/debug, not shown as truth.
        sessionCwds[session] = workingDirectory
        Log.d("herdr-rtui", "cwd: $workingDirectory")
    }

    override fun onMouseShapeChanged(session: TerminalSession, shape: Int) {
        runOnUiThread {
            if (sessions.getOrNull(currentSession) == session) {
                terminalView.setMouseShape(shape)
            }
        }
    }

    override fun onDesktopNotification(
        session: TerminalSession, title: String?, body: String?
    ) {
        val cleanTitle = title?.trim()?.take(200).orEmpty()
            .ifEmpty { "herdr-rtui" }
        val cleanBody = body?.trim()?.take(500).orEmpty()
        if (cleanBody.isEmpty()) return
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            // On-demand: ask only when a program actually notifies.
            // This one is log-only; later ones post if granted.
            // Denial never blocks the terminal.
            Log.i("herdr-rtui", "notification (no permission): $cleanTitle: $cleanBody")
            runOnUiThread {
                requestPermissions(
                    arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 575
                )
            }
            return
        }
        val manager = getSystemService(Context.NOTIFICATION_SERVICE)
            as NotificationManager
        manager.createNotificationChannel(
            NotificationChannel(
                "terminal", "Terminal", NotificationManager.IMPORTANCE_DEFAULT
            )
        )
        val intent = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notification = Notification.Builder(this, "terminal")
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(cleanTitle)
            .setContentText(cleanBody)
            .setStyle(Notification.BigTextStyle().bigText(cleanBody))
            .setContentIntent(intent)
            .setAutoCancel(true)
            .build()
        manager.notify(nextNotificationId++, notification)
    }

    override fun onProgressReport(
        session: TerminalSession, state: Int, progress: Int
    ) {
        // OSC progress: 0=clear, 1=set, 2=error, 3=indeterminate.
        runOnUiThread {
            if (sessions.getOrNull(currentSession) != session) return@runOnUiThread
            when (state) {
                0 -> progressBar.visibility = View.GONE
                3 -> {
                    progressBar.isIndeterminate = true
                    progressBar.visibility = View.VISIBLE
                }
                else -> {
                    progressBar.isIndeterminate = progress < 0
                    if (progress >= 0) {
                        progressBar.progress = progress.coerceIn(0, 100)
                    }
                    progressBar.visibility = View.VISIBLE
                }
            }
            progressBar.contentDescription =
                "terminal progress state $state value $progress"
        }
    }

    override fun onOscClipboard(
        session: TerminalSession, location: Int,
        mimeTypes: Array<String>?, data: Array<ByteArray>?, clear: Boolean
    ): Int {
        // Text only in this layer; other MIME types are honestly
        // UNSUPPORTED, never fake-stored. Return codes are
        // TerminalOutput.OSC_CLIPBOARD_RESULT_* from the fork.
        if (sessions.getOrNull(currentSession) != session) {
            return TerminalOutput.OSC_CLIPBOARD_RESULT_DENIED
        }
        if (location != 0) return TerminalOutput.OSC_CLIPBOARD_RESULT_UNSUPPORTED
        val clipboard = getSystemService(Context.CLIPBOARD_SERVICE)
            as ClipboardManager
        if (clear) {
            clipboard.clearPrimaryClip()
            return TerminalOutput.OSC_CLIPBOARD_RESULT_SUCCESS
        }
        if (mimeTypes == null || data == null || mimeTypes.size != data.size) {
            return TerminalOutput.OSC_CLIPBOARD_RESULT_INVALID_DATA
        }
        var text: String? = null
        for (i in mimeTypes.indices) {
            val mime = mimeTypes[i].lowercase().substringBefore(';').trim()
            if (data[i].size > 64 * 1024 * 1024) {
                return TerminalOutput.OSC_CLIPBOARD_RESULT_INVALID_DATA
            }
            if (mime == "text/plain" || mime.startsWith("text/")) {
                val decoded = runCatching {
                    String(data[i], Charsets.UTF_8)
                }.getOrNull() ?: return TerminalOutput.OSC_CLIPBOARD_RESULT_INVALID_DATA
                if (text == null) text = decoded
            } else {
                return TerminalOutput.OSC_CLIPBOARD_RESULT_UNSUPPORTED
            }
        }
        val value = text ?: return TerminalOutput.OSC_CLIPBOARD_RESULT_UNSUPPORTED
        clipboard.setPrimaryClip(ClipData.newPlainText("herdr-rtui", value))
        return TerminalOutput.OSC_CLIPBOARD_RESULT_SUCCESS
    }

    override fun onOscClipboardRead(
        session: TerminalSession, location: Int, mimeType: String?
    ): ByteArray? {
        // Write-only OSC clipboard (refs #575): a program running in
        // the terminal must not silently read the user's clipboard.
        // There is no consent prompt in this layer yet, so reads are
        // denied (null = unavailable, per fork semantics) until a
        // consent flow exists. Writes stay text-only, current
        // session only (onOscClipboard above). User-initiated paste
        // (onPasteTextFromClipboard) is unaffected.
        Log.i("herdr-rtui", "OSC clipboard read denied (write-only)")
        return null
    }

    override fun setTerminalShellPid(session: TerminalSession, pid: Int) {
        sessionPids[session] = pid
        Log.d("herdr-rtui", "shell pid: $pid")
    }

    override fun onSessionFinished(finishedSession: TerminalSession) {
        runOnUiThread {
            val index = sessions.indexOf(finishedSession)
            if (index >= 0) sessionNames[index] = sessionNames[index] + " (exited)"
            rebuildSessionChips()
            statusChip.text = "session exited"
            if (::headerRow.isInitialized) headerRow.visibility = View.VISIBLE
        }
    }

    override fun onCopyTextToClipboard(session: TerminalSession, text: String) {
        val clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clipboard.setPrimaryClip(ClipData.newPlainText("herdr-rtui", text))
    }

    override fun onPasteTextFromClipboard(session: TerminalSession?) {
        pasteFromClipboard()
    }

    override fun onBell(session: TerminalSession) {}
    override fun onColorsChanged(session: TerminalSession) {}
    override fun onTerminalCursorStateChange(state: Boolean) {}
    override fun getTerminalCursorStyle(): Int? = null

    // ---- logging (both client interfaces) --------------------------------

    override fun logError(tag: String, message: String) { Log.e(tag, message) }
    override fun logWarn(tag: String, message: String) { Log.w(tag, message) }
    override fun logInfo(tag: String, message: String) { Log.i(tag, message) }
    override fun logDebug(tag: String, message: String) { Log.d(tag, message) }
    override fun logVerbose(tag: String, message: String) { Log.v(tag, message) }
    override fun logStackTraceWithMessage(tag: String, message: String, e: Exception) {
        Log.e(tag, message, e)
    }
    override fun logStackTrace(tag: String, e: Exception) { Log.e(tag, "stack", e) }

    companion object {
        // Basic utilities only; keep in sync with android/busybox/config.
        private val APPLETS = listOf(
            "sh", "ash", "ls", "cp", "mv", "rm", "mkdir", "rmdir", "cat",
            "echo", "printf", "grep", "egrep", "fgrep", "sed", "awk", "vi",
            "tar", "gzip", "gunzip", "unzip", "wget", "ping", "ps", "kill",
            "df", "du", "find", "xargs", "sort", "uniq", "head", "tail",
            "wc", "chmod", "ln", "readlink", "basename", "dirname",
            "sha256sum", "md5sum", "date", "env", "which", "clear", "less",
            "more", "diff", "patch", "touch", "pwd", "sleep", "true",
            "false", "test", "[", "expr", "cut", "tr", "tee", "id",
            "whoami", "hostname", "uname", "free", "uptime", "dmesg",
            "base64", "cksum", "cmp", "comm", "dd", "expand", "fold",
            "getopt", "groups", "hexdump", "od", "printenv", "realpath",
            "seq", "stat", "strings", "tac", "time", "timeout", "tty",
            "yes", "killall", "busybox"
        )
    }
}
