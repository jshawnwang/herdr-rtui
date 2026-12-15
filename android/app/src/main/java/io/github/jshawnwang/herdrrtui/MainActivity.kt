package io.github.jshawnwang.herdrrtui

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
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
import android.widget.ScrollView
import android.widget.TextView
import com.termux.terminal.TerminalSession
import com.termux.terminal.TerminalSessionClient
import com.termux.view.TerminalView
import com.termux.view.TerminalViewClient
import java.io.File
import java.nio.file.Files

/**
 * herdr-rtui for Android, slice 1: a thin modern layer around the same
 * herdr-rtui. This activity owns touch, keyboard, tabs and theme only;
 * spaces/status/mods stay in herdr-rtui itself (later slices wire the
 * Pane and Inbox tabs to it). Slice 1 proves the shell: BusyBox ash in
 * a PTY, extra keys, sticky modifiers, Ctrl-B shortcut panel, composer.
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
    private var busybox: File? = null
    private var herdrRtui: File? = null

    private lateinit var terminalView: TerminalView
    private lateinit var statusChip: TextView
    private lateinit var sessionRow: LinearLayout
    private lateinit var panelRow: HorizontalScrollView
    private lateinit var composerRow: LinearLayout
    private lateinit var composerInput: EditText
    private lateinit var inboxView: View
    private lateinit var paneView: View
    private lateinit var shellView: View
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
        setContentView(buildLayout())
        newSession()
        selectTab(2) // Shell first in slice 1; Inbox becomes home later.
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
        busybox = File(nativeDir, "libbusybox.so").takeIf { it.exists() }
        herdrRtui = File(nativeDir, "libherdr-rtui.so").takeIf { it.exists() }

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

        // Managed profile, rewritten each launch; user edits go in ~/.profile.
        File(homeDir, ".profile.herdr").writeText(
            """
            # Managed by herdr-rtui Android layer. Edit ~/.profile instead.
            PS1='~ ${'$'} '
            alias ll='ls -la'
            if [ -x "${'$'}HERDR_NATIVE_DIR/libherdr-rtui.so" ]; then
              :
            else
              herdr-rtui() {
                echo "herdr-rtui binary is not bundled in this build yet."
                echo "Drop an aarch64 Android build in ~/bin, or wait for the"
                echo "slice that bundles it. Shell + BusyBox are real; see About."
              }
            fi
            [ -f ~/.profile ] && . ~/.profile
            echo "Shell ready. Type herdr-rtui to enter."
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
        return arrayOf(
            "HOME=${homeDir.absolutePath}",
            "PATH=$path",
            "TERM=xterm-256color",
            "LANG=C.UTF-8",
            "ENV=${File(homeDir, ".profile.herdr").absolutePath}",
            "HERDR_NATIVE_DIR=${nativeDir.absolutePath}",
            "TMPDIR=${cacheDir.absolutePath}",
            "SHELL=${busybox?.absolutePath ?: "/system/bin/sh"}"
        )
    }

    private fun newSession() {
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
        sessionNames.add(if (sessions.size == 1) "shell" else "shell ${sessions.size}")
        attachSession(sessions.lastIndex)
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
        val shell = if (busybox != null) "BusyBox ash" else "/system/bin/sh (no BusyBox in this build)"
        val rtui = if (herdrRtui != null) "rtui bundled" else "rtui not bundled yet"
        statusChip.text = "slice 1 · $shell · $rtui"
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
            setPadding(dp(10), dp(6), dp(10), dp(6))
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
        }

        // Header: name + honest status chip.
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(14), dp(10), dp(14), dp(6))
        }
        header.addView(TextView(this).apply {
            text = "herdr-rtui"
            setTextColor(fg)
            textSize = 18f
            typeface = Typeface.MONOSPACE
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        })
        statusChip = TextView(this).apply {
            setTextColor(muted)
            textSize = 11f
            typeface = Typeface.MONOSPACE
        }
        header.addView(statusChip)
        root.addView(header)

        inboxView = placeholder(
            "Inbox — needs-you list (later slice)",
            "Approvals, blocked and done terminals as cards, sorted needs-you " +
                "first, rendered by this layer from herdr-rtui state. Not wired " +
                "in slice 1; nothing here is live data."
        )
        paneView = placeholder(
            "Pane — same herdr-rtui, full screen (later slice)",
            "The Pane tab will run the same herdr-rtui binary in this terminal " +
                "surface, with the shortcut panel and composer around it.\n\n" +
                aboutText()
        )
        shellView = buildShellView()

        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f
            )
        }
        for (view in listOf(inboxView, paneView, shellView)) {
            view.layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.MATCH_PARENT
            )
            content.addView(view)
        }
        root.addView(content)

        // Bottom tabs.
        val tabs = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        listOf("Inbox", "Pane", "Shell").forEachIndexed { index, label ->
            val tab = button(label) { selectTab(index) }
            tab.layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            tabButtons.add(tab)
            tabs.addView(tab)
        }
        root.addView(tabs)
        return root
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
            "Terminal emulator/view: Termux libraries, Apache-2.0.\n" +
            "BusyBox (basic utilities, ash shell): GPL-2.0-only, separate " +
            "binary, never linked into herdr-rtui. Corresponding source: " +
            "the pinned upstream tarball plus android/busybox/ config and " +
            "build script in the herdr-rtui repository; see android/README.md."

    private fun buildShellView(): View {
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        // Session chips + new session (Termux-like shell feel).
        val sessionBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(2), dp(8), dp(2))
        }
        sessionRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        sessionBar.addView(HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            addView(sessionRow)
        })
        sessionBar.addView(button("+ New") { newSession() })
        column.addView(sessionBar)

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

        // Extra-keys rows.
        column.addView(
            keyRow(
                listOf(
                    "Esc" to "\u001B", "/" to "/", "-" to "-", "Home" to "\u001B[H",
                    "↑" to "\u001B[A", "End" to "\u001B[F", "PgUp" to "\u001B[5~"
                )
            )
        )

        val row2 = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row2.addView(button("Tab") { sendModified("\t") })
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
        column.addView(HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            addView(row2)
        })

        // Composer: write a line with the phone keyboard, send it whole.
        // Raw toggle hides it and types straight into the terminal.
        composerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(4), dp(8), dp(8))
        }
        composerInput = EditText(this).apply {
            hint = "Compose message…"
            setTextColor(fg)
            setHintTextColor(muted)
            setBackgroundColor(surface)
            typeface = Typeface.MONOSPACE
            imeOptions = EditorInfo.IME_ACTION_SEND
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
        inboxView.visibility = if (index == 0) View.VISIBLE else View.GONE
        paneView.visibility = if (index == 1) View.VISIBLE else View.GONE
        shellView.visibility = if (index == 2) View.VISIBLE else View.GONE
        tabButtons.forEachIndexed { i, tab ->
            tab.setTextColor(if (i == index) accent else muted)
        }
        if (index == 2) terminalView.requestFocus()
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

    override fun onSessionFinished(finishedSession: TerminalSession) {
        runOnUiThread {
            val index = sessions.indexOf(finishedSession)
            if (index >= 0) sessionNames[index] = sessionNames[index] + " (exited)"
            rebuildSessionChips()
            statusChip.text = "session exited · + New for another shell"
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
