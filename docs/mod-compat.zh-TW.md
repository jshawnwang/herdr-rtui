# Mod 相容性清單

由 `scripts/mod-compat.py generate` 產生 — 請勿手改。分類在 `compat/classification.json` 人工審核；upstream 新增 export/method 未分類會讓 CI 失敗（`scripts/mod-compat.py check`）。

Upstream: `herdrdev/herdr-app` @ `3b155aa71d89` (Apache-2.0 (names/kinds only; no source vendored)).

分類：**same** = 與 upstream 形狀/行為相同；**approximated** = 可用但有文件化的 cell/形狀差異（含誠實 stub）；**unsupported** = throw/reject/不存在；**untested** = 存在或僅型別，尚未對 upstream 驗證。

## Exports (280)

| same（相同） | approximated（近似） | unsupported（不支援） | untested（未驗證） |
|---|---|---|---|
| 4 | 86 | 73 | 117 |

### `buffer`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `Buffer` (class) | approximated |  | stdlib facade (same as upstream registration); surface subset |

### `crypto`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `Hash` (interface) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `createHash` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `randomBytes` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `randomUUID` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `webcrypto` (const) | approximated |  | stdlib facade (same as upstream registration); surface subset |

### `fs/promises`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `Dirent` (interface) | unsupported |  | stub module: reads degrade empty, writes throw |
| `MakeDirectoryOptions` (interface) | unsupported |  | stub module: reads degrade empty, writes throw |
| `exists` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `mkdir` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `readFile` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `readdir` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `rmdir` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `unlink` (function) | unsupported |  | stub module: reads degrade empty, writes throw |
| `writeFile` (function) | unsupported |  | stub module: reads degrade empty, writes throw |

### `gpui-base`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `Accordion` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AccordionHeader` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AccordionItem` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AccordionPanel` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AccordionTrigger` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `Avatar` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AvatarFallback` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `AvatarImage` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `Button` (const) | approximated | 1 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `CalendarDate` (type) | untested |  | type-only; member shapes in methods table |
| `CalendarState` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `CalendarStateHandle` (interface) | untested |  | type-only; member shapes in methods table |
| `Checkbox` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `Collapsible` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `ColorToken` (type) | untested |  | type-only; member shapes in methods table |
| `ColorTokens` (type) | untested |  | type-only; member shapes in methods table |
| `Combobox` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `ComponentType` (interface) | untested |  | type-only; member shapes in methods table |
| `DatePicker` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `DockArea` (interface) | untested |  | type-only; member shapes in methods table |
| `DockAreaElement` (interface) | untested |  | type-only; member shapes in methods table |
| `DockDrop` (interface) | untested |  | type-only; member shapes in methods table |
| `DockGroup` (interface) | untested |  | type-only; member shapes in methods table |
| `DockPanel` (interface) | untested |  | type-only; member shapes in methods table |
| `DockPanelOptions` (interface) | untested |  | type-only; member shapes in methods table |
| `DockPlacement` (type) | untested |  | type-only; member shapes in methods table |
| `DockRegion` (interface) | untested |  | type-only; member shapes in methods table |
| `DockTab` (interface) | untested |  | type-only; member shapes in methods table |
| `Editor` (const) | approximated | 1 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `EditorState` (interface) | untested | 1 | type-only; member shapes in methods table |
| `HoverCard` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `InlineToken` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenClickEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenContext` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenHoverEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenSpan` (interface) | untested |  | type-only; member shapes in methods table |
| `Input` (const) | approximated | 7 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `InputContent` (interface) | untested |  | type-only; member shapes in methods table |
| `InputEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `InputRange` (interface) | untested |  | type-only; member shapes in methods table |
| `InputState` (interface) | untested | 7 | type-only; member shapes in methods table |
| `ItemRange` (type) | untested |  | type-only; member shapes in methods table |
| `Link` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `NumberInput` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `OtpEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `OtpInput` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `OtpState` (interface) | untested |  | type-only; member shapes in methods table |
| `Pagination` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `PaginationEntry` (type) | untested |  | type-only; member shapes in methods table |
| `PartType` (interface) | untested |  | type-only; member shapes in methods table |
| `Placement` (type) | untested |  | type-only; member shapes in methods table |
| `Popover` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `Popup` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `Progress` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `ProgressIndicator` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `ProgressTrack` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `Radio` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `RadioGroup` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `RadiusTokens` (interface) | untested |  | type-only; member shapes in methods table |
| `ScrollHandle` (interface) | untested | 5 | type-only; member shapes in methods table |
| `ScrollPosition` (interface) | untested |  | type-only; member shapes in methods table |
| `Scrollbar` (const) | approximated | 2 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `ScrollbarMode` (type) | untested |  | type-only; member shapes in methods table |
| `Select` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `SemanticThemeTokens` (interface) | untested |  | type-only; member shapes in methods table |
| `Slider` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `SliderIndicator` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `SliderState` (interface) | untested |  | type-only; member shapes in methods table |
| `SliderThumb` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `SliderTrack` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `SliderValue` (type) | untested |  | type-only; member shapes in methods table |
| `SpacingTokens` (interface) | untested |  | type-only; member shapes in methods table |
| `Switch` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `Tab` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `Table` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableBody` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableCaption` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableCell` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableHead` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableHeader` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TableRow` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `Tabs` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `TextStyleToken` (interface) | untested |  | type-only; member shapes in methods table |
| `TextView` (const) | approximated | 1 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `TextViewElement` (interface) | untested |  | type-only; member shapes in methods table |
| `TextViewSelection` (interface) | untested |  | type-only; member shapes in methods table |
| `Textarea` (const) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `TextareaState` (interface) | untested |  | type-only; member shapes in methods table |
| `Theme` (interface) | untested |  | type-only; member shapes in methods table |
| `Toggle` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `ToggleGroup` (const) | unsupported |  | absent from rtui builder modules (import undefined) |
| `TypographyTokens` (interface) | untested |  | type-only; member shapes in methods table |
| `VirtualListScrollHandle` (interface) | untested |  | type-only; member shapes in methods table |
| `dock_area` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `dock_content` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `h_flex` (function) | approximated | 34 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `h_resizable` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `h_virtual_list` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `pagination_items` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `resizable_panel` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `set_theme` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `v_flex` (function) | approximated | 27 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `v_resizable` (function) | unsupported |  | absent from rtui builder modules (import undefined) |
| `v_virtual_list` (function) | approximated | 1 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |

### `gpui-component`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `InlineToken` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenClickEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenContext` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenHoverEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `InlineTokenSpan` (interface) | untested |  | type-only; member shapes in methods table |
| `InputContent` (interface) | untested |  | type-only; member shapes in methods table |
| `InputRange` (interface) | untested |  | type-only; member shapes in methods table |

### `gpui-fps`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `FpsMonitorOptions` (interface) | unsupported |  | no rtui equivalent |
| `fps_monitor` (function) | unsupported |  | no rtui equivalent |
| `fps_monitor_visible` (function) | unsupported |  | no rtui equivalent |
| `hide_fps_monitor` (function) | unsupported |  | no rtui equivalent |
| `show_fps_monitor` (function) | unsupported |  | no rtui equivalent |

### `gpui-kit`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `AbsoluteLength` (type) | untested |  | type-only; member shapes in methods table |
| `ActionEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `Anchor` (type) | untested |  | type-only; member shapes in methods table |
| `AsyncContext` (interface) | untested |  | type-only; member shapes in methods table |
| `Axis` (type) | untested |  | type-only; member shapes in methods table |
| `Background` (interface) | untested | 2 | type-only; member shapes in methods table |
| `BackgroundStop` (interface) | untested |  | type-only; member shapes in methods table |
| `Capslock` (interface) | untested |  | type-only; member shapes in methods table |
| `ClickEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `Color` (type) | untested |  | type-only; member shapes in methods table |
| `Context` (interface) | untested |  | type-only; member shapes in methods table |
| `DefiniteLength` (type) | untested |  | type-only; member shapes in methods table |
| `Element` (type) | untested |  | type-only; member shapes in methods table |
| `Entity` (interface) | untested |  | type-only; member shapes in methods table |
| `FocusHandle` (interface) | untested |  | type-only; member shapes in methods table |
| `HostValue` (type) | untested |  | type-only; member shapes in methods table |
| `ItemRange` (interface) | untested |  | type-only; member shapes in methods table |
| `KeyBinding` (interface) | untested |  | type-only; member shapes in methods table |
| `KeyEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `Length` (type) | untested |  | type-only; member shapes in methods table |
| `Modifiers` (interface) | untested |  | type-only; member shapes in methods table |
| `ModifiersChangedEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `MouseButton` (type) | untested |  | type-only; member shapes in methods table |
| `MouseButtonEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `MouseMoveEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `NativeElement` (interface) | untested |  | type-only; member shapes in methods table |
| `Path` (interface) | untested |  | type-only; member shapes in methods table |
| `PathBuilder` (interface) | untested | 3 | type-only; member shapes in methods table |
| `PinchEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `Point` (interface) | untested |  | type-only; member shapes in methods table |
| `Role` (type) | untested |  | type-only; member shapes in methods table |
| `ScrollWheelEvent` (interface) | untested |  | type-only; member shapes in methods table |
| `Size` (interface) | untested |  | type-only; member shapes in methods table |
| `Storage` (interface) | untested |  | type-only; member shapes in methods table |
| `Task` (interface) | untested |  | type-only; member shapes in methods table |
| `Timer` (interface) | untested |  | type-only; member shapes in methods table |
| `View` (class) | approximated | 24 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `ViewClass` (type) | untested |  | type-only; member shapes in methods table |
| `Window` (interface) | untested |  | type-only; member shapes in methods table |
| `div` (function) | approximated | 37 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `image` (function) | approximated | 19 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `list` (function) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `svg` (function) | approximated | 24 | cell builder/component approximation (fluent Proxy; unknown methods no-op) |
| `uniform_list` (function) | approximated |  | cell builder/component approximation (fluent Proxy; unknown methods no-op) |

### `gpui-shell`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `DialogOptions` (interface) | untested |  | type-only; member shapes in methods table |
| `ElementBounds` (interface) | untested |  | type-only; member shapes in methods table |
| `LengthString` (type) | untested |  | type-only; member shapes in methods table |
| `LoopPolicy` (interface) | untested |  | type-only; member shapes in methods table |
| `MotionEasing` (type) | untested |  | type-only; member shapes in methods table |
| `MotionProperty` (type) | untested |  | type-only; member shapes in methods table |
| `PathCoordinate` (type) | untested |  | type-only; member shapes in methods table |
| `Props` (type) | untested |  | type-only; member shapes in methods table |
| `ScopePhase` (type) | untested |  | type-only; member shapes in methods table |
| `SpringPolicy` (interface) | untested |  | type-only; member shapes in methods table |
| `TaskOptions` (interface) | untested |  | type-only; member shapes in methods table |
| `ToastOptions` (interface) | untested |  | type-only; member shapes in methods table |
| `TransitionPolicy` (interface) | untested |  | type-only; member shapes in methods table |

### `herdr`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `AgentInfo` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `ExecResult` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `FolderWatch` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `HandleLink` (type) | untested |  | type-only; field shapes not verified against rtui values |
| `LinkClick` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `OverlaySpec` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `PaneInfo` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `PaneScroll` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `Program` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `SpaceInfo` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `Status` (type) | untested |  | type-only; field shapes not verified against rtui values |
| `TabInfo` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `TerminalCell` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `TerminalSelectionState` (interface) | untested |  | type-only; field shapes not verified against rtui values |
| `agents` (function) | approximated | 9 | derived from terminals; program/pane/tab synthesized |
| `appHome` (function) | approximated | 1 | stub: always "" (shape mismatch; mods expanding paths break) |
| `checking` (function) | same | 3 | true during --check, false otherwise |
| `closeOverlay` (function) | same | 18 | closes overlay by id |
| `commands` (function) | approximated |  | lists supported run subset with args (refs #424); about text generic |
| `exec` (function) | approximated | 11 | argv-only real env {code,stdout,stderr}+truncated, 8MiB/stream, 30s/600s; options.on rejected, demo/snapshot/check reject |
| `feedbackAttachImages` (function) | unsupported |  | absent from herdr module |
| `feedbackClearImages` (function) | unsupported |  | absent from herdr module |
| `feedbackPasteImage` (function) | unsupported |  | absent from herdr module |
| `feedbackPickImages` (function) | unsupported |  | absent from herdr module |
| `feedbackPreview` (function) | unsupported |  | absent from herdr module |
| `focused` (function) | approximated | 4 | bool in rtui vs object\|null upstream (===true / .pane breaks) |
| `fonts` (function) | approximated |  | stub: always [] |
| `hc` (function) | same | 8 | argv form execs discovered hc like upstream (cwd=home,30s,8MiB/stream,nonzero=code,check runs real); demo/snapshot reject (no upstream equivalent); typed form is rtui extension |
| `home` (function) | same | 9 | real user home, also demo/check/snapshot (refs #416) |
| `keys` (function) | approximated | 6 | stub: always [] |
| `knownAgents` (function) | unsupported | 1 | throws not-supported |
| `layout` (function) | approximated | 11 | stub: always null |
| `layoutOptions` (function) | approximated | 4 | stub: always {} |
| `layouts` (function) | approximated | 1 | stub: always [] |
| `machines` (function) | approximated | 3 | label/detail + name/layout synthesized |
| `nextCommand` (function) | unsupported | 1 | rejects: host owns keys |
| `nextSystemNotificationClick` (function) | unsupported |  | absent from herdr module |
| `notify` (function) | approximated |  | status bar + bell/OSC9 rate-limited; not OS toast; object/string forms |
| `openOverlay` (function) | approximated | 15 | dialog/popup/window in cells, gesture-bound, px~8/cell; spec.layout unsupported |
| `panes` (function) | approximated | 19 | derived from terminals; branch/app null, movable false |
| `pickFiles` (function) | unsupported |  | rejects: no picker in terminal client |
| `pickFolder` (function) | unsupported |  | rejects: no picker in terminal client |
| `placement` (function) | approximated | 1 | stub: always null |
| `playSound` (function) | approximated | 1 | no-op stub |
| `presentUpdateNotes` (function) | unsupported |  | absent from herdr module |
| `props` (function) | approximated | 25 | overlay props + overlay id; {} for strip mod |
| `readTextFile` (function) | approximated | 4 | guarded read under workdir/config roots, 64KiB cap vs upstream 1MiB; options.on ignored/rejected path |
| `run` (function) | approximated | 32 | 37/82 upstream commands mapped (same/approx per docs/mod-compat.md run table, refs #424); known arg validation sync throw, dispatch async toast on failure; unsupported/unknown honest toast; refresh is rtui extension |
| `sendFeedback` (function) | unsupported |  | absent from herdr module |
| `setAgentOrder` (function) | approximated | 2 | no-op stub; sidebar order host-owned |
| `setBadge` (function) | approximated |  | status-bar slot, 4-cell cap, semantic colour; not dock icon; pinned mods retain badge on pinned button (refs #557) |
| `setShared` (function) | approximated | 19 | in-memory, re-renders this mod |
| `setWindowTitle` (function) | approximated |  | no-op stub |
| `settings` (function) | approximated | 8 | only {prefix} |
| `shared` (function) | approximated | 21 | in-memory per session, not persisted/shared across mods as upstream |
| `spaces` (function) | approximated | 20 | real machine/space grouping; folder/branch/tabs synthesized |
| `systemNotify` (function) | unsupported |  | absent from herdr module (import is undefined) |
| `telemetry` (function) | approximated |  | stub: always null |
| `terminalRows` (function) | unsupported |  | rejects |
| `terminals` (function) | approximated | 7 | label/detail/address/output + name/title/status aliases; not full upstream record |
| `theme` (function) | approximated | 22 | fixed rtui palette, upstream token names |
| `themes` (function) | approximated |  | single synthetic rtui theme |
| `updates` (function) | unsupported | 3 | rejects |
| `watchFolder` (function) | unsupported | 4 | rejects; poll snapshot data instead |
| `window` (function) | approximated | 20 | stub: always null |
| `withdrawSystemNotification` (function) | unsupported |  | absent from herdr module |
| `writeTextFile` (function) | unsupported |  | rejects: no file writes from rtui mods |

### `net`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `Socket` (interface) | unsupported |  | no rtui equivalent |
| `connect` (function) | unsupported |  | no rtui equivalent |

### `os`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `EOL` (const) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `arch` (function) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `platform` (function) | approximated |  | stub values (platform/arch); run/exit not equivalent |

### `path`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `basename` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `dirname` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `join` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `resolve` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |

### `process`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `CommandOutput` (interface) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `arch` (const) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `exit` (function) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `nextTick` (function) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `platform` (const) | approximated |  | stub values (platform/arch); run/exit not equivalent |
| `run` (function) | approximated |  | stub values (platform/arch); run/exit not equivalent |

### `url`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `URL` (const) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `URLSearchParams` (const) | approximated |  | stdlib facade (same as upstream registration); surface subset |

### `websocket`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `WebSocket` (const) | unsupported |  | no rtui equivalent |
| `WebSocketConnectOptions` (interface) | unsupported |  | no rtui equivalent |
| `WebSocketSocket` (interface) | unsupported |  | no rtui equivalent |
| `WebSocketType` (interface) | unsupported |  | no rtui equivalent |

### `zlib`

| 項目 | 分類 | shipped-mod 使用次數 | 說明 |
|---|---|---|---|
| `deflateSync` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `gunzipSync` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `gzipSync` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |
| `inflateSync` (function) | approximated |  | stdlib facade (same as upstream registration); surface subset |

## Interface/fluent methods（依名稱） (3570)

| same（相同） | approximated（近似） | unsupported（不支援） | untested（未驗證） |
|---|---|---|---|
| 11 | 1458 | 157 | 1944 |

| 項目 | 分類 | shipped-mod 使用次數 | owners |
|---|---|---|---|
| `.child()` | same | 1078 | gpui-kit.NativeElement |
| `.text_color()` | approximated | 332 | gpui-kit.NativeElement |
| `.when()` | same | 307 | gpui-kit.NativeElement |
| `.bg()` | approximated | 231 | gpui-kit.NativeElement |
| `.flex_none()` | approximated | 205 | gpui-kit.NativeElement |
| `.items_center()` | approximated | 179 | gpui-kit.NativeElement |
| `.gap()` | approximated | 178 | gpui-kit.NativeElement |
| `.text_size()` | approximated | 175 | gpui-kit.NativeElement |
| `.map()` | untested | 171 | gpui-kit.NativeElement |
| `.h()` | approximated | 167 | gpui-kit.NativeElement |
| `.notify()` | approximated | 167 | gpui-kit.Context |
| `.id()` | same | 161 | gpui-base.DockPanel, gpui-base.DockTab, gpui-kit.NativeElement |
| `.rounded()` | approximated | 131 | gpui-kit.NativeElement |
| `.px()` | approximated | 118 | gpui-kit.NativeElement |
| `.size()` | approximated | 118 | gpui-base.DockPanelOptions, gpui-base.DockRegion, gpui-base.TextStyleToken |
| `.on_click()` | same | 110 | gpui-kit.NativeElement |
| `.flex_1()` | approximated | 99 | gpui-kit.NativeElement |
| `.w()` | approximated | 93 | gpui-kit.NativeElement |
| `.hover()` | approximated | 84 | gpui-kit.NativeElement |
| `.border_color()` | approximated | 66 | gpui-kit.NativeElement |
| `.children()` | same | 61 | gpui-kit.NativeElement |
| `.justify_center()` | approximated | 61 | gpui-kit.NativeElement |
| `.min_w()` | approximated | 61 | gpui-kit.NativeElement |
| `.stop_propagation()` | approximated | 61 | gpui-kit.Context |
| `.p()` | approximated | 59 | gpui-kit.NativeElement |
| `.replace()` | untested | 57 | gpui-base.EditorState, gpui-base.InputState, gpui-base.TextareaState |
| `.cursor_pointer()` | approximated | 54 | gpui-kit.NativeElement |
| `.truncate()` | approximated | 53 | gpui-kit.NativeElement |
| `.size_full()` | approximated | 49 | gpui-kit.NativeElement |
| `.flex()` | approximated | 45 | gpui-kit.NativeElement |
| `.on_mouse_down()` | unsupported | 42 | gpui-kit.NativeElement |
| `.spawn()` | approximated | 42 | gpui-kit.Context |
| `.min_h()` | approximated | 40 | gpui-kit.NativeElement |
| `.relative()` | unsupported | 40 | gpui-kit.NativeElement |
| `.close()` | untested | 39 | gpui-kit.PathBuilder, gpui-kit.View, net.Socket |
| `.absolute()` | unsupported | 36 | gpui-kit.NativeElement |
| `.tooltip()` | unsupported | 36 | gpui-kit.NativeElement |
| `.pl()` | approximated | 27 | gpui-kit.NativeElement |
| `.border_1()` | approximated | 26 | gpui-kit.NativeElement |
| `.font_semibold()` | approximated | 26 | gpui-kit.NativeElement |
| `.new()` | approximated | 26 | gpui-base.ComponentType, gpui-base.PartType, gpui-kit.Context |
| `.every()` | untested | 24 | gpui-kit.Timer |
| `.focus()` | untested | 24 | gpui-base.EditorState, gpui-base.InputState, gpui-base.OtpState |
| `.top()` | untested | 24 | gpui-kit.NativeElement |
| `.w_full()` | approximated | 24 | gpui-kit.NativeElement |
| `.button()` | untested | 22 | gpui-kit.MouseButtonEvent |
| `.font_medium()` | approximated | 21 | gpui-kit.NativeElement |
| `.left()` | untested | 21 | gpui-kit.NativeElement |
| `.on()` | untested | 21 | gpui-base.CalendarStateHandle, gpui-base.DockArea, gpui-base.EditorState |
| `.pt()` | approximated | 21 | gpui-kit.NativeElement |
| `.py()` | approximated | 20 | gpui-kit.NativeElement |
| `.pb()` | approximated | 18 | gpui-kit.NativeElement |
| `.h_full()` | approximated | 17 | gpui-kit.NativeElement |
| `.pr()` | approximated | 17 | gpui-kit.NativeElement |
| `.max_w()` | approximated | 16 | gpui-kit.NativeElement |
| `.cancel()` | untested | 15 | gpui-kit.Task, herdr.FolderWatch |
| `.on_key_down()` | unsupported | 15 | gpui-kit.NativeElement |
| `.right()` | untested | 15 | gpui-kit.NativeElement |
| `.track_focus()` | unsupported | 15 | gpui-kit.NativeElement |
| `.after()` | untested | 14 | gpui-kit.Timer |
| `.justify_end()` | approximated | 14 | gpui-kit.NativeElement |
| `.mx()` | approximated | 14 | gpui-kit.NativeElement |
| `.setItem()` | untested | 14 | gpui-kit.Storage |
| `.focus_handle()` | approximated | 13 | gpui-kit.Context |
| `.opacity()` | approximated | 13 | gpui-kit.Background, gpui-kit.NativeElement |
| `.value()` | untested | 13 | gpui-base.CalendarStateHandle, gpui-base.EditorState, gpui-base.InputState |
| `.font_weight()` | approximated | 12 | gpui-kit.NativeElement |
| `.getItem()` | untested | 12 | gpui-kit.Storage |
| `.line_height()` | approximated | 12 | gpui-base.InlineTokenContext, gpui-base.TextStyleToken, gpui-component.InlineTokenContext |
| `.border_b()` | approximated | 11 | gpui-kit.NativeElement |
| `.border_t()` | approximated | 11 | gpui-kit.NativeElement |
| `.bottom()` | untested | 11 | gpui-kit.NativeElement |
| `.mt()` | approximated | 11 | gpui-kit.NativeElement |
| `.refresh()` | untested | 11 | gpui-kit.Window |
| `.scroll_to_item()` | untested | 11 | gpui-base.ScrollHandle, gpui-base.VirtualListScrollHandle |
| `.border()` | approximated | 10 | gpui-kit.NativeElement |
| `.items_start()` | approximated | 10 | gpui-kit.NativeElement |
| `.justify_between()` | approximated | 10 | gpui-kit.NativeElement |
| `.on_mouse_up()` | unsupported | 10 | gpui-kit.NativeElement |
| `.overflow_y_scrollbar()` | approximated | 10 | gpui-kit.NativeElement |
| `.spin()` | approximated | 9 | gpui-kit.NativeElement |
| `.flex_col()` | approximated | 8 | gpui-kit.NativeElement |
| `.from()` | untested | 8 | gpui-base.DockDrop, gpui-shell.LoopPolicy |
| `.on_size_change()` | unsupported | 8 | gpui-kit.NativeElement |
| `.overflow_y_scroll()` | approximated | 8 | gpui-kit.NativeElement |
| `.at()` | untested | 7 | herdr.OverlaySpec |
| `.key()` | untested | 7 | gpui-kit.KeyEvent, gpui-kit.Storage, herdr.OverlaySpec |
| `.space()` | untested | 7 | herdr.AgentInfo |
| `.accessibility_label()` | approximated | 6 | gpui-kit.NativeElement |
| `.border_l()` | approximated | 6 | gpui-kit.NativeElement |
| `.font_family()` | approximated | 6 | gpui-kit.NativeElement |
| `.is_done()` | untested | 6 | gpui-kit.Task |
| `.items_end()` | approximated | 6 | gpui-kit.NativeElement |
| `.line_to()` | approximated | 6 | gpui-kit.PathBuilder |
| `.mode()` | untested | 6 | gpui-kit.NativeElement |
| `.mr()` | approximated | 6 | gpui-kit.NativeElement |
| `.on_hover()` | unsupported | 6 | gpui-kit.NativeElement |
| `.on_mouse_move()` | unsupported | 6 | gpui-kit.NativeElement |
| `.overflow_hidden()` | approximated | 6 | gpui-kit.NativeElement |
| `.rounded_full()` | approximated | 6 | gpui-kit.NativeElement |
| `.set_value()` | untested | 6 | gpui-base.CalendarStateHandle, gpui-base.EditorState, gpui-base.InputState |
| `.track_scroll()` | untested | 6 | gpui-kit.NativeElement |
| `.write_to_clipboard()` | approximated | 6 | gpui-kit.Context |
| `.border_r()` | approximated | 5 | gpui-kit.NativeElement |
| `.flex_wrap()` | approximated | 5 | gpui-kit.NativeElement |
| `.loop()` | untested | 5 | gpui-kit.NativeElement |
| `.sleep()` | approximated | 5 | gpui-kit.Context |
| `.status()` | untested | 5 | herdr.AgentInfo, herdr.PaneInfo, herdr.SpaceInfo |
| `.font_bold()` | approximated | 4 | gpui-kit.NativeElement |
| `.inset_0()` | unsupported | 4 | gpui-kit.NativeElement |
| `.max_h()` | approximated | 4 | gpui-kit.NativeElement |
| `.mb()` | approximated | 4 | gpui-kit.NativeElement |
| `.paint_path()` | approximated | 4 | gpui-kit.Window |
| `.release()` | untested | 4 | gpui-base.CalendarStateHandle, gpui-base.DockArea, gpui-base.EditorState |
| `.self_end()` | approximated | 4 | gpui-kit.NativeElement |
| `.toString()` | untested | 4 | buffer.Buffer |
| `.active()` | approximated | 3 | gpui-base.DockPanel, gpui-base.DockTab, gpui-kit.NativeElement |
| `.build()` | untested | 3 | gpui-kit.PathBuilder |
| `.flex_initial()` | approximated | 3 | gpui-kit.NativeElement |
| `.flex_shrink()` | approximated | 3 | gpui-kit.NativeElement |
| `.my()` | approximated | 3 | gpui-kit.NativeElement |
| `.on_scroll_wheel()` | unsupported | 3 | gpui-kit.NativeElement |
| `.open()` | untested | 3 | gpui-base.DockRegion, gpui-kit.NativeElement |
| `.self_start()` | approximated | 3 | gpui-kit.NativeElement |
| `.since()` | untested | 3 | herdr.AgentInfo |
| `.text_center()` | approximated | 3 | gpui-kit.NativeElement |
| `.text_right()` | approximated | 3 | gpui-kit.NativeElement |
| `.underline()` | approximated | 3 | gpui-kit.NativeElement |
| `.action()` | untested | 2 | gpui-kit.ActionEvent, gpui-kit.KeyBinding |
| `.clear()` | untested | 2 | gpui-kit.Storage |
| `.flex_auto()` | approximated | 2 | gpui-kit.NativeElement |
| `.frames()` | untested | 2 | gpui-kit.NativeElement |
| `.input()` | untested | 2 | gpui-kit.NativeElement |
| `.load()` | untested | 2 | gpui-base.DockArea |
| `.ml()` | approximated | 2 | gpui-kit.NativeElement |
| `.move_to()` | approximated | 2 | gpui-kit.PathBuilder |
| `.on_action()` | unsupported | 2 | gpui-kit.NativeElement |
| `.on_mouse_down_out()` | unsupported | 2 | gpui-kit.NativeElement |
| `.on_window_mouse_move()` | unsupported | 2 | gpui-kit.NativeElement |
| `.overflow_x_scrollbar()` | approximated | 2 | gpui-kit.NativeElement |
| `.removeItem()` | untested | 2 | gpui-kit.Storage |
| `.rounded_bl()` | approximated | 2 | gpui-kit.NativeElement |
| `.add_polygon()` | approximated | 1 | gpui-kit.PathBuilder |
| `.bind_keys()` | approximated | 1 | gpui-kit.Context |
| `.blur()` | untested | 1 | gpui-base.EditorState, gpui-base.InputState, gpui-base.TextareaState |
| `.border_2()` | approximated | 1 | gpui-kit.NativeElement |
| `.cursor_text()` | unsupported | 1 | gpui-kit.NativeElement |
| `.flex_basis()` | approximated | 1 | gpui-kit.NativeElement |
| `.flex_grow()` | approximated | 1 | gpui-kit.NativeElement |
| `.footer()` | same | 1 | gpui-kit.NativeElement |
| `.frame()` | untested | 1 | herdr.OverlaySpec |
| `.hidden()` | untested | 1 | gpui-kit.NativeElement |
| `.items_stretch()` | approximated | 1 | gpui-kit.NativeElement |
| `.key_context()` | untested | 1 | gpui-kit.NativeElement |
| `.offset()` | untested | 1 | gpui-base.ScrollPosition, herdr.PaneScroll |
| `.open_url()` | approximated | 1 | gpui-kit.Context |
| `.overflow_x_scroll()` | approximated | 1 | gpui-kit.NativeElement |
| `.role()` | approximated | 1 | gpui-kit.NativeElement |
| `.rounded_t()` | approximated | 1 | gpui-kit.NativeElement |
| `.selectable()` | untested | 1 | gpui-base.TextViewElement |
| `.set_selected_range()` | untested | 1 | gpui-base.EditorState, gpui-base.InputState, gpui-base.TextareaState |
| `.shift()` | untested | 1 | gpui-base.InputEvent, gpui-kit.Modifiers |
| `.start()` | untested | 1 | gpui-kit.ItemRange, gpui-kit.NativeElement |
| `.tabs()` | untested | 1 | gpui-base.DockGroup, herdr.SpaceInfo |
| `.viewport_from_layout()` | untested | 1 | gpui-kit.NativeElement |
| `.viewport_size()` | untested | 1 | gpui-base.ScrollPosition, gpui-kit.Window |
| `.whitespace_nowrap()` | approximated | 1 | gpui-kit.NativeElement |

Unused by shipped mods (3403): `activate_window`:untested, `active_index`:unsupported, `add_panel`:untested, `address`:untested, `agent`:untested, `alt`:untested, `anchor`:untested, `app`:untested, `appearance`:untested, `arc_to`:untested, `aria_active_descendant`:untested, `aria_level`:untested, `aria_selected`:untested, `aspect_square`:approximated, `axis`:untested, `backdrop_dismissable`:untested, `block`:untested, `border_0`:approximated, `border_10`:approximated, `border_11`:approximated, `border_12`:approximated, `border_16`:approximated, `border_20`:approximated, `border_24`:approximated, `border_3`:approximated, `border_32`:approximated, `border_4`:approximated, `border_5`:approximated, `border_6`:approximated, `border_7`:approximated, `border_8`:approximated, `border_9`:approximated, `border_b_0`:approximated, `border_b_1`:approximated, `border_b_10`:approximated, `border_b_11`:approximated, `border_b_12`:approximated, `border_b_16`:approximated, `border_b_2`:approximated, `border_b_20`:approximated, `border_b_24`:approximated, `border_b_3`:approximated, `border_b_32`:approximated, `border_b_4`:approximated, `border_b_5`:approximated, `border_b_6`:approximated, `border_b_7`:approximated, `border_b_8`:approximated, `border_b_9`:approximated, `border_dashed`:approximated, `border_l_0`:approximated, `border_l_1`:approximated, `border_l_10`:approximated, `border_l_11`:approximated, `border_l_12`:approximated, `border_l_16`:approximated, `border_l_2`:approximated, `border_l_20`:approximated, `border_l_24`:approximated, `border_l_3`:approximated, `border_l_32`:approximated, `border_l_4`:approximated, `border_l_5`:approximated, `border_l_6`:approximated, `border_l_7`:approximated, `border_l_8`:approximated, `border_l_9`:approximated, `border_r_0`:approximated, `border_r_1`:approximated, `border_r_10`:approximated, `border_r_11`:approximated, `border_r_12`:approximated, `border_r_16`:approximated, `border_r_2`:approximated, `border_r_20`:approximated, `border_r_24`:approximated, `border_r_3`:approximated, `border_r_32`:approximated, `border_r_4`:approximated, `border_r_5`:approximated, `border_r_6`:approximated, `border_r_7`:approximated, `border_r_8`:approximated, `border_r_9`:approximated, `border_t_0`:approximated, `border_t_1`:approximated, `border_t_10`:approximated, `border_t_11`:approximated, `border_t_12`:approximated, `border_t_16`:approximated, `border_t_2`:approximated, `border_t_20`:approximated, `border_t_24`:approximated, `border_t_3`:approximated, `border_t_32`:approximated, `border_t_4`:approximated, `border_t_5`:approximated, `border_t_6`:approximated, `border_t_7`:approximated, `border_t_8`:approximated, `border_t_9`:approximated, `border_x`:approximated, `border_x_0`:approximated, `border_x_1`:approximated, `border_x_10`:approximated, `border_x_11`:approximated, `border_x_12`:approximated, `border_x_16`:approximated, `border_x_2`:approximated, `border_x_20`:approximated, `border_x_24`:approximated, `border_x_3`:approximated, `border_x_32`:approximated, `border_x_4`:approximated, `border_x_5`:approximated, `border_x_6`:approximated, `border_x_7`:approximated, `border_x_8`:approximated, `border_x_9`:approximated, `border_y`:approximated, `border_y_0`:approximated, `border_y_1`:approximated, `border_y_10`:approximated, `border_y_11`:approximated, `border_y_12`:approximated, `border_y_16`:approximated, `border_y_2`:approximated, `border_y_20`:approximated, `border_y_24`:approximated, `border_y_3`:approximated, `border_y_32`:approximated, `border_y_4`:approximated, `border_y_5`:approximated, `border_y_6`:approximated, `border_y_7`:approximated, `border_y_8`:approximated, `border_y_9`:approximated, `bottom_0`:untested, `bottom_0p5`:untested, `bottom_1`:untested, `bottom_10`:untested, `bottom_11`:untested, `bottom_112`:untested, `bottom_12`:untested, `bottom_128`:untested, `bottom_16`:untested, `bottom_1_12`:untested, `bottom_1_2`:untested, `bottom_1_3`:untested, `bottom_1_4`:untested, `bottom_1_5`:untested, `bottom_1_6`:untested, `bottom_1p5`:untested, `bottom_2`:untested, `bottom_20`:untested, `bottom_24`:untested, `bottom_2_3`:untested, `bottom_2_4`:untested, `bottom_2_5`:untested, `bottom_2p5`:untested, `bottom_3`:untested, `bottom_32`:untested, `bottom_3_4`:untested, `bottom_3_5`:untested, `bottom_3p5`:untested, `bottom_4`:untested, `bottom_40`:untested, `bottom_48`:untested, `bottom_4_5`:untested, `bottom_5`:untested, `bottom_56`:untested, `bottom_5_6`:untested, `bottom_6`:untested, `bottom_64`:untested, `bottom_7`:untested, `bottom_72`:untested, `bottom_8`:untested, `bottom_80`:untested, `bottom_9`:untested, `bottom_96`:untested, `bottom_auto`:untested, `bottom_full`:untested, `bottom_neg_0`:untested, `bottom_neg_0p5`:untested, `bottom_neg_1`:untested, `bottom_neg_10`:untested, `bottom_neg_11`:untested, `bottom_neg_112`:untested, `bottom_neg_12`:untested, `bottom_neg_128`:untested, `bottom_neg_16`:untested, `bottom_neg_1_12`:untested, `bottom_neg_1_2`:untested, `bottom_neg_1_3`:untested, `bottom_neg_1_4`:untested, `bottom_neg_1_5`:untested, `bottom_neg_1_6`:untested, `bottom_neg_1p5`:untested, `bottom_neg_2`:untested, `bottom_neg_20`:untested, `bottom_neg_24`:untested, `bottom_neg_2_3`:untested, `bottom_neg_2_4`:untested, `bottom_neg_2_5`:untested, `bottom_neg_2p5`:untested, `bottom_neg_3`:untested, `bottom_neg_32`:untested, `bottom_neg_3_4`:untested, `bottom_neg_3_5`:untested, `bottom_neg_3p5`:untested, `bottom_neg_4`:untested, `bottom_neg_40`:untested, `bottom_neg_48`:untested, `bottom_neg_4_5`:untested, `bottom_neg_5`:untested, `bottom_neg_56`:untested, `bottom_neg_5_6`:untested, `bottom_neg_6`:untested, `bottom_neg_64`:untested, `bottom_neg_7`:untested, `bottom_neg_72`:untested, `bottom_neg_8`:untested, `bottom_neg_80`:untested, `bottom_neg_9`:untested, `bottom_neg_96`:untested, `bottom_neg_full`:untested, `bottom_neg_px`:untested, `bottom_px`:untested, `bounds`:untested, `branch`:untested, `capslock`:untested, `caret_style`:untested, `cell_active_style`:untested, `cell_style`:untested, `changed_at`:untested, `checked`:approximated, `clear_toasts`:untested, `click_count`:untested, `closable`:untested, `close_all_dialogs`:untested, `close_delay`:untested, `close_dialog`:untested, `close_panel`:untested, `close_sheet`:untested, `code`:untested, `col_end_auto`:approximated, `col_span_full`:approximated, `col_start_auto`:approximated, `collapsed`:untested, `collapsible`:untested, `color`:untested, `color_space`:untested, `colors`:untested, `column_count`:untested, `connect`:untested, `constructor`:untested, `content`:same, `content_around`:approximated, `content_between`:approximated, `content_center`:approximated, `content_end`:approximated, `content_evenly`:approximated, `content_focus_handle`:approximated, `content_normal`:approximated, `content_size`:approximated, `content_start`:approximated, `content_stretch`:approximated, `context`:untested, `control`:untested, `controls_right`:untested, `cubic_bezier_to`:approximated, `cursor_alias`:unsupported, `cursor_col_resize`:unsupported, `cursor_context_menu`:unsupported, `cursor_copy`:unsupported, `cursor_crosshair`:unsupported, `cursor_default`:unsupported, `cursor_e_resize`:unsupported, `cursor_ew_resize`:unsupported, `cursor_grab`:unsupported, `cursor_grabbing`:unsupported, `cursor_move`:unsupported, `cursor_n_resize`:unsupported, `cursor_nesw_resize`:unsupported, `cursor_no_drop`:unsupported, `cursor_not_allowed`:unsupported, `cursor_ns_resize`:unsupported, `cursor_nwse_resize`:unsupported, `cursor_row_resize`:unsupported, `cursor_s_resize`:unsupported, `cursor_vertical_text`:unsupported, `cursor_w_resize`:unsupported, `curve_to`:approximated, `cwd`:untested, `damping`:untested, `dash_array`:untested, `debug`:untested, `debug_below`:untested, `debug_blue`:untested, `debug_green`:untested, `debug_pink`:untested, `debug_red`:untested, `debug_yellow`:untested, `decrement_button`:untested, `default_open`:untested, `delay`:untested, `delta`:untested, `delta_lines`:untested, `description`:untested, `disabled`:approximated, `dispatch_action`:untested, `dock`:untested, `dock_size`:untested, `drag_paths`:untested, `drag_tab`:untested, `draggable`:untested, `drop_indicator`:untested, `drop_tab`:untested, `droppable`:untested, `dump`:untested, `duration`:untested, `easing`:untested, `empty_group`:untested, `end`:untested, `epsilon`:untested, `escape_dismissable`:untested, `fallback`:same, `flex_col_reverse`:approximated, `flex_grow_0`:approximated, `flex_grow_1`:approximated, `flex_nowrap`:approximated, `flex_row`:approximated, `flex_row_reverse`:approximated, `flex_shrink_0`:approximated, `flex_shrink_1`:approximated, `flex_wrap_reverse`:approximated, `flush`:untested, `focus_next`:unsupported, `focus_prev`:unsupported, `focused`:untested, `folder`:untested, `font_black`:approximated, `font_extrabold`:approximated, `font_extralight`:approximated, `font_light`:approximated, `font_normal`:approximated, `font_thin`:approximated, `frame_budget`:untested, `from_bottom`:untested, `function`:untested, `gap_0`:approximated, `gap_0p5`:untested, `gap_1`:approximated, `gap_10`:approximated, `gap_11`:approximated, `gap_112`:approximated, `gap_12`:approximated, `gap_128`:approximated, `gap_16`:approximated, `gap_1_12`:untested, `gap_1_2`:untested, `gap_1_3`:untested, `gap_1_4`:untested, `gap_1_5`:untested, `gap_1_6`:untested, `gap_1p5`:untested, `gap_2`:approximated, `gap_20`:approximated, `gap_24`:approximated, `gap_2_3`:untested, `gap_2_4`:untested, `gap_2_5`:untested, `gap_2p5`:untested, `gap_3`:approximated, `gap_32`:approximated, `gap_3_4`:untested, `gap_3_5`:untested, `gap_3p5`:untested, `gap_4`:approximated, `gap_40`:approximated, `gap_48`:approximated, `gap_4_5`:untested, `gap_5`:approximated, `gap_56`:approximated, `gap_5_6`:untested, `gap_6`:approximated, `gap_64`:approximated, `gap_7`:approximated, `gap_72`:approximated, `gap_8`:approximated, `gap_80`:approximated, `gap_9`:approximated, `gap_96`:approximated, `gap_full`:untested, `gap_neg_0`:untested, `gap_neg_0p5`:untested, `gap_neg_1`:untested, `gap_neg_10`:untested, `gap_neg_11`:untested, `gap_neg_112`:untested, `gap_neg_12`:untested, `gap_neg_128`:untested, `gap_neg_16`:untested, `gap_neg_1_12`:untested, `gap_neg_1_2`:untested, `gap_neg_1_3`:untested, `gap_neg_1_4`:untested, `gap_neg_1_5`:untested, `gap_neg_1_6`:untested, `gap_neg_1p5`:untested, `gap_neg_2`:untested, `gap_neg_20`:untested, `gap_neg_24`:untested, `gap_neg_2_3`:untested, `gap_neg_2_4`:untested, `gap_neg_2_5`:untested, `gap_neg_2p5`:untested, `gap_neg_3`:untested, `gap_neg_32`:untested, `gap_neg_3_4`:untested, `gap_neg_3_5`:untested, `gap_neg_3p5`:untested, `gap_neg_4`:untested, `gap_neg_40`:untested, `gap_neg_48`:untested, `gap_neg_4_5`:untested, `gap_neg_5`:untested, `gap_neg_56`:untested, `gap_neg_5_6`:untested, `gap_neg_6`:untested, `gap_neg_64`:untested, `gap_neg_7`:untested, `gap_neg_72`:untested, `gap_neg_8`:untested, `gap_neg_80`:untested, `gap_neg_9`:untested, `gap_neg_96`:untested, `gap_neg_full`:untested, `gap_neg_px`:untested, `gap_px`:untested, `gap_x`:approximated, `gap_x_0`:approximated, `gap_x_0p5`:untested, `gap_x_1`:approximated, `gap_x_10`:approximated, `gap_x_11`:approximated, `gap_x_112`:approximated, `gap_x_12`:approximated, `gap_x_128`:approximated, `gap_x_16`:approximated, `gap_x_1_12`:untested, `gap_x_1_2`:untested, `gap_x_1_3`:untested, `gap_x_1_4`:untested, `gap_x_1_5`:untested, `gap_x_1_6`:untested, `gap_x_1p5`:untested, `gap_x_2`:approximated, `gap_x_20`:approximated, `gap_x_24`:approximated, `gap_x_2_3`:untested, `gap_x_2_4`:untested, `gap_x_2_5`:untested, `gap_x_2p5`:untested, `gap_x_3`:approximated, `gap_x_32`:approximated, `gap_x_3_4`:untested, `gap_x_3_5`:untested, `gap_x_3p5`:untested, `gap_x_4`:approximated, `gap_x_40`:approximated, `gap_x_48`:approximated, `gap_x_4_5`:untested, `gap_x_5`:approximated, `gap_x_56`:approximated, `gap_x_5_6`:untested, `gap_x_6`:approximated, `gap_x_64`:approximated, `gap_x_7`:approximated, `gap_x_72`:approximated, `gap_x_8`:approximated, `gap_x_80`:approximated, `gap_x_9`:approximated, `gap_x_96`:approximated, `gap_x_full`:untested, `gap_x_neg_0`:untested, `gap_x_neg_0p5`:untested, `gap_x_neg_1`:untested, `gap_x_neg_10`:untested, `gap_x_neg_11`:untested, `gap_x_neg_112`:untested, `gap_x_neg_12`:untested, `gap_x_neg_128`:untested, `gap_x_neg_16`:untested, `gap_x_neg_1_12`:untested, `gap_x_neg_1_2`:untested, `gap_x_neg_1_3`:untested, `gap_x_neg_1_4`:untested, `gap_x_neg_1_5`:untested, `gap_x_neg_1_6`:untested, `gap_x_neg_1p5`:untested, `gap_x_neg_2`:untested, `gap_x_neg_20`:untested, `gap_x_neg_24`:untested, `gap_x_neg_2_3`:untested, `gap_x_neg_2_4`:untested, `gap_x_neg_2_5`:untested, `gap_x_neg_2p5`:untested, `gap_x_neg_3`:untested, `gap_x_neg_32`:untested, `gap_x_neg_3_4`:untested, `gap_x_neg_3_5`:untested, `gap_x_neg_3p5`:untested, `gap_x_neg_4`:untested, `gap_x_neg_40`:untested, `gap_x_neg_48`:untested, `gap_x_neg_4_5`:untested, `gap_x_neg_5`:untested, `gap_x_neg_56`:untested, `gap_x_neg_5_6`:untested, `gap_x_neg_6`:untested, `gap_x_neg_64`:untested, `gap_x_neg_7`:untested, `gap_x_neg_72`:untested, `gap_x_neg_8`:untested, `gap_x_neg_80`:untested, `gap_x_neg_9`:untested, `gap_x_neg_96`:untested, `gap_x_neg_full`:untested, `gap_x_neg_px`:untested, `gap_x_px`:untested, `gap_y`:approximated, `gap_y_0`:approximated, `gap_y_0p5`:untested, `gap_y_1`:approximated, `gap_y_10`:approximated, `gap_y_11`:approximated, `gap_y_112`:approximated, `gap_y_12`:approximated, `gap_y_128`:approximated, `gap_y_16`:approximated, `gap_y_1_12`:untested, `gap_y_1_2`:untested, `gap_y_1_3`:untested, `gap_y_1_4`:untested, `gap_y_1_5`:untested, `gap_y_1_6`:untested, `gap_y_1p5`:untested, `gap_y_2`:approximated, `gap_y_20`:approximated, `gap_y_24`:approximated, `gap_y_2_3`:untested, `gap_y_2_4`:untested, `gap_y_2_5`:untested, `gap_y_2p5`:untested, `gap_y_3`:approximated, `gap_y_32`:approximated, `gap_y_3_4`:untested, `gap_y_3_5`:untested, `gap_y_3p5`:untested, `gap_y_4`:approximated, `gap_y_40`:approximated, `gap_y_48`:approximated, `gap_y_4_5`:untested, `gap_y_5`:approximated, `gap_y_56`:approximated, `gap_y_5_6`:untested, `gap_y_6`:approximated, `gap_y_64`:approximated, `gap_y_7`:approximated, `gap_y_72`:approximated, `gap_y_8`:approximated, `gap_y_80`:approximated, `gap_y_9`:approximated, `gap_y_96`:approximated, `gap_y_full`:untested, `gap_y_neg_0`:untested, `gap_y_neg_0p5`:untested, `gap_y_neg_1`:untested, `gap_y_neg_10`:untested, `gap_y_neg_11`:untested, `gap_y_neg_112`:untested, `gap_y_neg_12`:untested, `gap_y_neg_128`:untested, `gap_y_neg_16`:untested, `gap_y_neg_1_12`:untested, `gap_y_neg_1_2`:untested, `gap_y_neg_1_3`:untested, `gap_y_neg_1_4`:untested, `gap_y_neg_1_5`:untested, `gap_y_neg_1_6`:untested, `gap_y_neg_1p5`:untested, `gap_y_neg_2`:untested, `gap_y_neg_20`:untested, `gap_y_neg_24`:untested, `gap_y_neg_2_3`:untested, `gap_y_neg_2_4`:untested, `gap_y_neg_2_5`:untested, `gap_y_neg_2p5`:untested, `gap_y_neg_3`:untested, `gap_y_neg_32`:untested, `gap_y_neg_3_4`:untested, `gap_y_neg_3_5`:untested, `gap_y_neg_3p5`:untested, `gap_y_neg_4`:untested, `gap_y_neg_40`:untested, `gap_y_neg_48`:untested, `gap_y_neg_4_5`:untested, `gap_y_neg_5`:untested, `gap_y_neg_56`:untested, `gap_y_neg_5_6`:untested, `gap_y_neg_6`:untested, `gap_y_neg_64`:untested, `gap_y_neg_7`:untested, `gap_y_neg_72`:untested, `gap_y_neg_8`:untested, `gap_y_neg_80`:untested, `gap_y_neg_9`:untested, `gap_y_neg_96`:untested, `gap_y_neg_full`:untested, `gap_y_neg_px`:untested, `gap_y_px`:untested, `grid`:approximated, `h_0`:approximated, `h_0p5`:approximated, `h_1`:approximated, `h_10`:approximated, `h_11`:approximated, `h_112`:approximated, `h_12`:approximated, `h_128`:approximated, `h_16`:approximated, `h_1_12`:approximated, `h_1_2`:approximated, `h_1_3`:approximated, `h_1_4`:approximated, `h_1_5`:approximated, `h_1_6`:approximated, `h_1p5`:approximated, `h_2`:approximated, `h_20`:approximated, `h_24`:approximated, `h_2_3`:approximated, `h_2_4`:approximated, `h_2_5`:approximated, `h_2p5`:approximated, `h_3`:approximated, `h_32`:approximated, `h_3_4`:approximated, `h_3_5`:approximated, `h_3p5`:approximated, `h_4`:approximated, `h_40`:approximated, `h_48`:approximated, `h_4_5`:approximated, `h_5`:approximated, `h_56`:approximated, `h_5_6`:approximated, `h_6`:approximated, `h_64`:approximated, `h_7`:approximated, `h_72`:approximated, `h_8`:approximated, `h_80`:approximated, `h_9`:approximated, `h_96`:approximated, `h_auto`:approximated, `h_flex`:approximated, `h_neg_0`:approximated, `h_neg_0p5`:approximated, `h_neg_1`:approximated, `h_neg_10`:approximated, `h_neg_11`:approximated, `h_neg_112`:approximated, `h_neg_12`:approximated, `h_neg_128`:approximated, `h_neg_16`:approximated, `h_neg_1_12`:approximated, `h_neg_1_2`:approximated, `h_neg_1_3`:approximated, `h_neg_1_4`:approximated, `h_neg_1_5`:approximated, `h_neg_1_6`:approximated, `h_neg_1p5`:approximated, `h_neg_2`:approximated, `h_neg_20`:approximated, `h_neg_24`:approximated, `h_neg_2_3`:approximated, `h_neg_2_4`:approximated, `h_neg_2_5`:approximated, `h_neg_2p5`:approximated, `h_neg_3`:approximated, `h_neg_32`:approximated, `h_neg_3_4`:approximated, `h_neg_3_5`:approximated, `h_neg_3p5`:approximated, `h_neg_4`:approximated, `h_neg_40`:approximated, `h_neg_48`:approximated, `h_neg_4_5`:approximated, `h_neg_5`:approximated, `h_neg_56`:approximated, `h_neg_5_6`:approximated, `h_neg_6`:approximated, `h_neg_64`:approximated, `h_neg_7`:approximated, `h_neg_72`:approximated, `h_neg_8`:approximated, `h_neg_80`:approximated, `h_neg_9`:approximated, `h_neg_96`:approximated, `h_neg_full`:approximated, `h_neg_px`:approximated, `h_px`:approximated, `has_active_dialog`:untested, `has_active_sheet`:untested, `has_dock`:untested, `header`:same, `headers`:untested, `height`:untested, `highlight_range`:untested, `hovered`:unsupported, `href`:untested, `icon`:untested, `image`:untested, `increment_button`:untested, `indeterminate`:untested, `index`:untested, `init`:untested, `inset`:untested, `inset_0p5`:unsupported, `inset_1`:unsupported, `inset_10`:unsupported, `inset_11`:unsupported, `inset_112`:unsupported, `inset_12`:unsupported, `inset_128`:unsupported, `inset_16`:unsupported, `inset_1_12`:unsupported, `inset_1_2`:unsupported, `inset_1_3`:unsupported, `inset_1_4`:unsupported, `inset_1_5`:unsupported, `inset_1_6`:unsupported, `inset_1p5`:unsupported, `inset_2`:unsupported, `inset_20`:unsupported, `inset_24`:unsupported, `inset_2_3`:unsupported, `inset_2_4`:unsupported, `inset_2_5`:unsupported, `inset_2p5`:unsupported, `inset_3`:unsupported, `inset_32`:unsupported, `inset_3_4`:unsupported, `inset_3_5`:unsupported, `inset_3p5`:unsupported, `inset_4`:unsupported, `inset_40`:unsupported, `inset_48`:unsupported, `inset_4_5`:unsupported, `inset_5`:unsupported, `inset_56`:unsupported, `inset_5_6`:unsupported, `inset_6`:unsupported, `inset_64`:unsupported, `inset_7`:unsupported, `inset_72`:unsupported, `inset_8`:unsupported, `inset_80`:unsupported, `inset_9`:unsupported, `inset_96`:unsupported, `inset_auto`:unsupported, `inset_full`:unsupported, `inset_neg_0`:unsupported, `inset_neg_0p5`:unsupported, `inset_neg_1`:unsupported, `inset_neg_10`:unsupported, `inset_neg_11`:unsupported, `inset_neg_112`:unsupported, `inset_neg_12`:unsupported, `inset_neg_128`:unsupported, `inset_neg_16`:unsupported, `inset_neg_1_12`:unsupported, `inset_neg_1_2`:unsupported, `inset_neg_1_3`:unsupported, `inset_neg_1_4`:unsupported, `inset_neg_1_5`:unsupported, `inset_neg_1_6`:unsupported, `inset_neg_1p5`:unsupported, `inset_neg_2`:unsupported, `inset_neg_20`:unsupported, `inset_neg_24`:unsupported, `inset_neg_2_3`:unsupported, `inset_neg_2_4`:unsupported, `inset_neg_2_5`:unsupported, `inset_neg_2p5`:unsupported, `inset_neg_3`:unsupported, `inset_neg_32`:unsupported, `inset_neg_3_4`:unsupported, `inset_neg_3_5`:unsupported, `inset_neg_3p5`:unsupported, `inset_neg_4`:unsupported, `inset_neg_40`:unsupported, `inset_neg_48`:unsupported, `inset_neg_4_5`:unsupported, `inset_neg_5`:unsupported, `inset_neg_56`:unsupported, `inset_neg_5_6`:unsupported, `inset_neg_6`:unsupported, `inset_neg_64`:unsupported, `inset_neg_7`:unsupported, `inset_neg_72`:unsupported, `inset_neg_8`:unsupported, `inset_neg_80`:unsupported, `inset_neg_9`:unsupported, `inset_neg_96`:unsupported, `inset_neg_full`:unsupported, `inset_neg_px`:unsupported, `inset_px`:unsupported, `invisible`:untested, `is_dark`:untested, `is_dock_open`:untested, `is_focused`:untested, `is_fullscreen`:untested, `is_held`:untested, `is_locked`:untested, `is_masked`:untested, `is_maximized`:untested, `is_window_active`:untested, `is_zoomed`:untested, `italic`:approximated, `items_baseline`:approximated, `justify_around`:approximated, `justify_evenly`:approximated, `justify_start`:approximated, `keep`:untested, `keep_mounted`:untested, `key_char`:untested, `keystroke`:untested, `kind`:untested, `layout`:untested, `left_0`:untested, `left_0p5`:untested, `left_1`:untested, `left_10`:untested, `left_11`:untested, `left_112`:untested, `left_12`:untested, `left_128`:untested, `left_16`:untested, `left_1_12`:untested, `left_1_2`:untested, `left_1_3`:untested, `left_1_4`:untested, `left_1_5`:untested, `left_1_6`:untested, `left_1p5`:untested, `left_2`:untested, `left_20`:untested, `left_24`:untested, `left_2_3`:untested, `left_2_4`:untested, `left_2_5`:untested, `left_2p5`:untested, `left_3`:untested, `left_32`:untested, `left_3_4`:untested, `left_3_5`:untested, `left_3p5`:untested, `left_4`:untested, `left_40`:untested, `left_48`:untested, `left_4_5`:untested, `left_5`:untested, `left_56`:untested, `left_5_6`:untested, `left_6`:untested, `left_64`:untested, `left_7`:untested, `left_72`:untested, `left_8`:untested, `left_80`:untested, `left_9`:untested, `left_96`:untested, `left_auto`:untested, `left_full`:untested, `left_neg_0`:untested, `left_neg_0p5`:untested, `left_neg_1`:untested, `left_neg_10`:untested, `left_neg_11`:untested, `left_neg_112`:untested, `left_neg_12`:untested, `left_neg_128`:untested, `left_neg_16`:untested, `left_neg_1_12`:untested, `left_neg_1_2`:untested, `left_neg_1_3`:untested, `left_neg_1_4`:untested, `left_neg_1_5`:untested, `left_neg_1_6`:untested, `left_neg_1p5`:untested, `left_neg_2`:untested, `left_neg_20`:untested, `left_neg_24`:untested, `left_neg_2_3`:untested, `left_neg_2_4`:untested, `left_neg_2_5`:untested, `left_neg_2p5`:untested, `left_neg_3`:untested, `left_neg_32`:untested, `left_neg_3_4`:untested, `left_neg_3_5`:untested, `left_neg_3p5`:untested, `left_neg_4`:untested, `left_neg_40`:untested, `left_neg_48`:untested, `left_neg_4_5`:untested, `left_neg_5`:untested, `left_neg_56`:untested, `left_neg_5_6`:untested, `left_neg_6`:untested, `left_neg_64`:untested, `left_neg_7`:untested, `left_neg_72`:untested, `left_neg_8`:untested, `left_neg_80`:untested, `left_neg_9`:untested, `left_neg_96`:untested, `left_neg_full`:untested, `left_neg_px`:untested, `left_px`:untested, `len`:untested, `length`:untested, `level`:untested, `lg`:untested, `line_through`:untested, `link`:untested, `localStorage`:untested, `local_position`:untested, `locked`:untested, `m`:approximated, `m_0`:approximated, `m_0p5`:untested, `m_1`:approximated, `m_10`:approximated, `m_11`:approximated, `m_112`:approximated, `m_12`:approximated, `m_128`:approximated, `m_16`:approximated, `m_1_12`:untested, `m_1_2`:untested, `m_1_3`:untested, `m_1_4`:untested, `m_1_5`:untested, `m_1_6`:untested, `m_1p5`:untested, `m_2`:approximated, `m_20`:approximated, `m_24`:approximated, `m_2_3`:untested, `m_2_4`:untested, `m_2_5`:untested, `m_2p5`:untested, `m_3`:approximated, `m_32`:approximated, `m_3_4`:untested, `m_3_5`:untested, `m_3p5`:untested, `m_4`:approximated, `m_40`:approximated, `m_48`:approximated, `m_4_5`:untested, `m_5`:approximated, `m_56`:approximated, `m_5_6`:untested, `m_6`:approximated, `m_64`:approximated, `m_7`:approximated, `m_72`:approximated, `m_8`:approximated, `m_80`:approximated, `m_9`:approximated, `m_96`:approximated, `m_auto`:untested, `m_full`:untested, `m_neg_0`:untested, `m_neg_0p5`:untested, `m_neg_1`:untested, `m_neg_10`:untested, `m_neg_11`:untested, `m_neg_112`:untested, `m_neg_12`:untested, `m_neg_128`:untested, `m_neg_16`:untested, `m_neg_1_12`:untested, `m_neg_1_2`:untested, `m_neg_1_3`:untested, `m_neg_1_4`:untested, `m_neg_1_5`:untested, `m_neg_1_6`:untested, `m_neg_1p5`:untested, `m_neg_2`:untested, `m_neg_20`:untested, `m_neg_24`:untested, `m_neg_2_3`:untested, `m_neg_2_4`:untested, `m_neg_2_5`:untested, `m_neg_2p5`:untested, `m_neg_3`:untested, `m_neg_32`:untested, `m_neg_3_4`:untested, `m_neg_3_5`:untested, `m_neg_3p5`:untested, `m_neg_4`:untested, `m_neg_40`:untested, `m_neg_48`:untested, `m_neg_4_5`:untested, `m_neg_5`:untested, `m_neg_56`:untested, `m_neg_5_6`:untested, `m_neg_6`:untested, `m_neg_64`:untested, `m_neg_7`:untested, `m_neg_72`:untested, `m_neg_8`:untested, `m_neg_80`:untested, `m_neg_9`:untested, `m_neg_96`:untested, `m_neg_full`:untested, `m_neg_px`:untested, `m_px`:untested, `machine`:untested, `max_h_0`:approximated, `max_h_0p5`:approximated, `max_h_1`:approximated, `max_h_10`:approximated, `max_h_11`:approximated, `max_h_112`:approximated, `max_h_12`:approximated, `max_h_128`:approximated, `max_h_16`:approximated, `max_h_1_12`:approximated, `max_h_1_2`:approximated, `max_h_1_3`:approximated, `max_h_1_4`:approximated, `max_h_1_5`:approximated, `max_h_1_6`:approximated, `max_h_1p5`:approximated, `max_h_2`:approximated, `max_h_20`:approximated, `max_h_24`:approximated, `max_h_2_3`:approximated, `max_h_2_4`:approximated, `max_h_2_5`:approximated, `max_h_2p5`:approximated, `max_h_3`:approximated, `max_h_32`:approximated, `max_h_3_4`:approximated, `max_h_3_5`:approximated, `max_h_3p5`:approximated, `max_h_4`:approximated, `max_h_40`:approximated, `max_h_48`:approximated, `max_h_4_5`:approximated, `max_h_5`:approximated, `max_h_56`:approximated, `max_h_5_6`:approximated, `max_h_6`:approximated, `max_h_64`:approximated, `max_h_7`:approximated, `max_h_72`:approximated, `max_h_8`:approximated, `max_h_80`:approximated, `max_h_9`:approximated, `max_h_96`:approximated, `max_h_auto`:approximated, `max_h_full`:approximated, `max_h_neg_0`:approximated, `max_h_neg_0p5`:approximated, `max_h_neg_1`:approximated, `max_h_neg_10`:approximated, `max_h_neg_11`:approximated, `max_h_neg_112`:approximated, `max_h_neg_12`:approximated, `max_h_neg_128`:approximated, `max_h_neg_16`:approximated, `max_h_neg_1_12`:approximated, `max_h_neg_1_2`:approximated, `max_h_neg_1_3`:approximated, `max_h_neg_1_4`:approximated, `max_h_neg_1_5`:approximated, `max_h_neg_1_6`:approximated, `max_h_neg_1p5`:approximated, `max_h_neg_2`:approximated, `max_h_neg_20`:approximated, `max_h_neg_24`:approximated, `max_h_neg_2_3`:approximated, `max_h_neg_2_4`:approximated, `max_h_neg_2_5`:approximated, `max_h_neg_2p5`:approximated, `max_h_neg_3`:approximated, `max_h_neg_32`:approximated, `max_h_neg_3_4`:approximated, `max_h_neg_3_5`:approximated, `max_h_neg_3p5`:approximated, `max_h_neg_4`:approximated, `max_h_neg_40`:approximated, `max_h_neg_48`:approximated, `max_h_neg_4_5`:approximated, `max_h_neg_5`:approximated, `max_h_neg_56`:approximated, `max_h_neg_5_6`:approximated, `max_h_neg_6`:approximated, `max_h_neg_64`:approximated, `max_h_neg_7`:approximated, `max_h_neg_72`:approximated, `max_h_neg_8`:approximated, `max_h_neg_80`:approximated, `max_h_neg_9`:approximated, `max_h_neg_96`:approximated, `max_h_neg_full`:approximated, `max_h_neg_px`:approximated, `max_h_px`:approximated, `max_size`:untested, `max_size_0`:untested, `max_size_0p5`:untested, `max_size_1`:untested, `max_size_10`:untested, `max_size_11`:untested, `max_size_112`:untested, `max_size_12`:untested, `max_size_128`:untested, `max_size_16`:untested, `max_size_1_12`:untested, `max_size_1_2`:untested, `max_size_1_3`:untested, `max_size_1_4`:untested, `max_size_1_5`:untested, `max_size_1_6`:untested, `max_size_1p5`:untested, `max_size_2`:untested, `max_size_20`:untested, `max_size_24`:untested, `max_size_2_3`:untested, `max_size_2_4`:untested, `max_size_2_5`:untested, `max_size_2p5`:untested, `max_size_3`:untested, `max_size_32`:untested, `max_size_3_4`:untested, `max_size_3_5`:untested, `max_size_3p5`:untested, `max_size_4`:untested, `max_size_40`:untested, `max_size_48`:untested, `max_size_4_5`:untested, `max_size_5`:untested, `max_size_56`:untested, `max_size_5_6`:untested, `max_size_6`:untested, `max_size_64`:untested, `max_size_7`:untested, `max_size_72`:untested, `max_size_8`:untested, `max_size_80`:untested, `max_size_9`:untested, `max_size_96`:untested, `max_size_auto`:untested, `max_size_full`:untested, `max_size_neg_0`:untested, `max_size_neg_0p5`:untested, `max_size_neg_1`:untested, `max_size_neg_10`:untested, `max_size_neg_11`:untested, `max_size_neg_112`:untested, `max_size_neg_12`:untested, `max_size_neg_128`:untested, `max_size_neg_16`:untested, `max_size_neg_1_12`:untested, `max_size_neg_1_2`:untested, `max_size_neg_1_3`:untested, `max_size_neg_1_4`:untested, `max_size_neg_1_5`:untested, `max_size_neg_1_6`:untested, `max_size_neg_1p5`:untested, `max_size_neg_2`:untested, `max_size_neg_20`:untested, `max_size_neg_24`:untested, `max_size_neg_2_3`:untested, `max_size_neg_2_4`:untested, `max_size_neg_2_5`:untested, `max_size_neg_2p5`:untested, `max_size_neg_3`:untested, `max_size_neg_32`:untested, `max_size_neg_3_4`:untested, `max_size_neg_3_5`:untested, `max_size_neg_3p5`:untested, `max_size_neg_4`:untested, `max_size_neg_40`:untested, `max_size_neg_48`:untested, `max_size_neg_4_5`:untested, `max_size_neg_5`:untested, `max_size_neg_56`:untested, `max_size_neg_5_6`:untested, `max_size_neg_6`:untested, `max_size_neg_64`:untested, `max_size_neg_7`:untested, `max_size_neg_72`:untested, `max_size_neg_8`:untested, `max_size_neg_80`:untested, `max_size_neg_9`:untested, `max_size_neg_96`:untested, `max_size_neg_full`:untested, `max_size_neg_px`:untested, `max_size_px`:untested, `max_value`:untested, `max_w_0`:approximated, `max_w_0p5`:approximated, `max_w_1`:approximated, `max_w_10`:approximated, `max_w_11`:approximated, `max_w_112`:approximated, `max_w_12`:approximated, `max_w_128`:approximated, `max_w_16`:approximated, `max_w_1_12`:approximated, `max_w_1_2`:approximated, `max_w_1_3`:approximated, `max_w_1_4`:approximated, `max_w_1_5`:approximated, `max_w_1_6`:approximated, `max_w_1p5`:approximated, `max_w_2`:approximated, `max_w_20`:approximated, `max_w_24`:approximated, `max_w_2_3`:approximated, `max_w_2_4`:approximated, `max_w_2_5`:approximated, `max_w_2p5`:approximated, `max_w_3`:approximated, `max_w_32`:approximated, `max_w_3_4`:approximated, `max_w_3_5`:approximated, `max_w_3p5`:approximated, `max_w_4`:approximated, `max_w_40`:approximated, `max_w_48`:approximated, `max_w_4_5`:approximated, `max_w_5`:approximated, `max_w_56`:approximated, `max_w_5_6`:approximated, `max_w_6`:approximated, `max_w_64`:approximated, `max_w_7`:approximated, `max_w_72`:approximated, `max_w_8`:approximated, `max_w_80`:approximated, `max_w_9`:approximated, `max_w_96`:approximated, `max_w_auto`:approximated, `max_w_full`:approximated, `max_w_neg_0`:approximated, `max_w_neg_0p5`:approximated, `max_w_neg_1`:approximated, `max_w_neg_10`:approximated, `max_w_neg_11`:approximated, `max_w_neg_112`:approximated, `max_w_neg_12`:approximated, `max_w_neg_128`:approximated, `max_w_neg_16`:approximated, `max_w_neg_1_12`:approximated, `max_w_neg_1_2`:approximated, `max_w_neg_1_3`:approximated, `max_w_neg_1_4`:approximated, `max_w_neg_1_5`:approximated, `max_w_neg_1_6`:approximated, `max_w_neg_1p5`:approximated, `max_w_neg_2`:approximated, `max_w_neg_20`:approximated, `max_w_neg_24`:approximated, `max_w_neg_2_3`:approximated, `max_w_neg_2_4`:approximated, `max_w_neg_2_5`:approximated, `max_w_neg_2p5`:approximated, `max_w_neg_3`:approximated, `max_w_neg_32`:approximated, `max_w_neg_3_4`:approximated, `max_w_neg_3_5`:approximated, `max_w_neg_3p5`:approximated, `max_w_neg_4`:approximated, `max_w_neg_40`:approximated, `max_w_neg_48`:approximated, `max_w_neg_4_5`:approximated, `max_w_neg_5`:approximated, `max_w_neg_56`:approximated, `max_w_neg_5_6`:approximated, `max_w_neg_6`:approximated, `max_w_neg_64`:approximated, `max_w_neg_7`:approximated, `max_w_neg_72`:approximated, `max_w_neg_8`:approximated, `max_w_neg_80`:approximated, `max_w_neg_9`:approximated, `max_w_neg_96`:approximated, `max_w_neg_full`:approximated, `max_w_neg_px`:approximated, `max_w_px`:approximated, `mb_0`:approximated, `mb_0p5`:untested, `mb_1`:approximated, `mb_10`:approximated, `mb_11`:approximated, `mb_112`:approximated, `mb_12`:approximated, `mb_128`:approximated, `mb_16`:approximated, `mb_1_12`:untested, `mb_1_2`:untested, `mb_1_3`:untested, `mb_1_4`:untested, `mb_1_5`:untested, `mb_1_6`:untested, `mb_1p5`:untested, `mb_2`:approximated, `mb_20`:approximated, `mb_24`:approximated, `mb_2_3`:untested, `mb_2_4`:untested, `mb_2_5`:untested, `mb_2p5`:untested, `mb_3`:approximated, `mb_32`:approximated, `mb_3_4`:untested, `mb_3_5`:untested, `mb_3p5`:untested, `mb_4`:approximated, `mb_40`:approximated, `mb_48`:approximated, `mb_4_5`:untested, `mb_5`:approximated, `mb_56`:approximated, `mb_5_6`:untested, `mb_6`:approximated, `mb_64`:approximated, `mb_7`:approximated, `mb_72`:approximated, `mb_8`:approximated, `mb_80`:approximated, `mb_9`:approximated, `mb_96`:approximated, `mb_auto`:untested, `mb_full`:untested, `mb_neg_0`:untested, `mb_neg_0p5`:untested, `mb_neg_1`:untested, `mb_neg_10`:untested, `mb_neg_11`:untested, `mb_neg_112`:untested, `mb_neg_12`:untested, `mb_neg_128`:untested, `mb_neg_16`:untested, `mb_neg_1_12`:untested, `mb_neg_1_2`:untested, `mb_neg_1_3`:untested, `mb_neg_1_4`:untested, `mb_neg_1_5`:untested, `mb_neg_1_6`:untested, `mb_neg_1p5`:untested, `mb_neg_2`:untested, `mb_neg_20`:untested, `mb_neg_24`:untested, `mb_neg_2_3`:untested, `mb_neg_2_4`:untested, `mb_neg_2_5`:untested, `mb_neg_2p5`:untested, `mb_neg_3`:untested, `mb_neg_32`:untested, `mb_neg_3_4`:untested, `mb_neg_3_5`:untested, `mb_neg_3p5`:untested, `mb_neg_4`:untested, `mb_neg_40`:untested, `mb_neg_48`:untested, `mb_neg_4_5`:untested, `mb_neg_5`:untested, `mb_neg_56`:untested, `mb_neg_5_6`:untested, `mb_neg_6`:untested, `mb_neg_64`:untested, `mb_neg_7`:untested, `mb_neg_72`:untested, `mb_neg_8`:untested, `mb_neg_80`:untested, `mb_neg_9`:untested, `mb_neg_96`:untested, `mb_neg_full`:untested, `mb_neg_px`:untested, `mb_px`:untested, `md`:untested, `min_h_0`:approximated, `min_h_0p5`:approximated, `min_h_1`:approximated, `min_h_10`:approximated, `min_h_11`:approximated, `min_h_112`:approximated, `min_h_12`:approximated, `min_h_128`:approximated, `min_h_16`:approximated, `min_h_1_12`:approximated, `min_h_1_2`:approximated, `min_h_1_3`:approximated, `min_h_1_4`:approximated, `min_h_1_5`:approximated, `min_h_1_6`:approximated, `min_h_1p5`:approximated, `min_h_2`:approximated, `min_h_20`:approximated, `min_h_24`:approximated, `min_h_2_3`:approximated, `min_h_2_4`:approximated, `min_h_2_5`:approximated, `min_h_2p5`:approximated, `min_h_3`:approximated, `min_h_32`:approximated, `min_h_3_4`:approximated, `min_h_3_5`:approximated, `min_h_3p5`:approximated, `min_h_4`:approximated, `min_h_40`:approximated, `min_h_48`:approximated, `min_h_4_5`:approximated, `min_h_5`:approximated, `min_h_56`:approximated, `min_h_5_6`:approximated, `min_h_6`:approximated, `min_h_64`:approximated, `min_h_7`:approximated, `min_h_72`:approximated, `min_h_8`:approximated, `min_h_80`:approximated, `min_h_9`:approximated, `min_h_96`:approximated, `min_h_auto`:approximated, `min_h_full`:approximated, `min_h_neg_0`:approximated, `min_h_neg_0p5`:approximated, `min_h_neg_1`:approximated, `min_h_neg_10`:approximated, `min_h_neg_11`:approximated, `min_h_neg_112`:approximated, `min_h_neg_12`:approximated, `min_h_neg_128`:approximated, `min_h_neg_16`:approximated, `min_h_neg_1_12`:approximated, `min_h_neg_1_2`:approximated, `min_h_neg_1_3`:approximated, `min_h_neg_1_4`:approximated, `min_h_neg_1_5`:approximated, `min_h_neg_1_6`:approximated, `min_h_neg_1p5`:approximated, `min_h_neg_2`:approximated, `min_h_neg_20`:approximated, `min_h_neg_24`:approximated, `min_h_neg_2_3`:approximated, `min_h_neg_2_4`:approximated, `min_h_neg_2_5`:approximated, `min_h_neg_2p5`:approximated, `min_h_neg_3`:approximated, `min_h_neg_32`:approximated, `min_h_neg_3_4`:approximated, `min_h_neg_3_5`:approximated, `min_h_neg_3p5`:approximated, `min_h_neg_4`:approximated, `min_h_neg_40`:approximated, `min_h_neg_48`:approximated, `min_h_neg_4_5`:approximated, `min_h_neg_5`:approximated, `min_h_neg_56`:approximated, `min_h_neg_5_6`:approximated, `min_h_neg_6`:approximated, `min_h_neg_64`:approximated, `min_h_neg_7`:approximated, `min_h_neg_72`:approximated, `min_h_neg_8`:approximated, `min_h_neg_80`:approximated, `min_h_neg_9`:approximated, `min_h_neg_96`:approximated, `min_h_neg_full`:approximated, `min_h_neg_px`:approximated, `min_h_px`:approximated, `min_size`:untested, `min_size_0`:untested, `min_size_0p5`:untested, `min_size_1`:untested, `min_size_10`:untested, `min_size_11`:untested, `min_size_112`:untested, `min_size_12`:untested, `min_size_128`:untested, `min_size_16`:untested, `min_size_1_12`:untested, `min_size_1_2`:untested, `min_size_1_3`:untested, `min_size_1_4`:untested, `min_size_1_5`:untested, `min_size_1_6`:untested, `min_size_1p5`:untested, `min_size_2`:untested, `min_size_20`:untested, `min_size_24`:untested, `min_size_2_3`:untested, `min_size_2_4`:untested, `min_size_2_5`:untested, `min_size_2p5`:untested, `min_size_3`:untested, `min_size_32`:untested, `min_size_3_4`:untested, `min_size_3_5`:untested, `min_size_3p5`:untested, `min_size_4`:untested, `min_size_40`:untested, `min_size_48`:untested, `min_size_4_5`:untested, `min_size_5`:untested, `min_size_56`:untested, `min_size_5_6`:untested, `min_size_6`:untested, `min_size_64`:untested, `min_size_7`:untested, `min_size_72`:untested, `min_size_8`:untested, `min_size_80`:untested, `min_size_9`:untested, `min_size_96`:untested, `min_size_auto`:untested, `min_size_full`:untested, `min_size_neg_0`:untested, `min_size_neg_0p5`:untested, `min_size_neg_1`:untested, `min_size_neg_10`:untested, `min_size_neg_11`:untested, `min_size_neg_112`:untested, `min_size_neg_12`:untested, `min_size_neg_128`:untested, `min_size_neg_16`:untested, `min_size_neg_1_12`:untested, `min_size_neg_1_2`:untested, `min_size_neg_1_3`:untested, `min_size_neg_1_4`:untested, `min_size_neg_1_5`:untested, `min_size_neg_1_6`:untested, `min_size_neg_1p5`:untested, `min_size_neg_2`:untested, `min_size_neg_20`:untested, `min_size_neg_24`:untested, `min_size_neg_2_3`:untested, `min_size_neg_2_4`:untested, `min_size_neg_2_5`:untested, `min_size_neg_2p5`:untested, `min_size_neg_3`:untested, `min_size_neg_32`:untested, `min_size_neg_3_4`:untested, `min_size_neg_3_5`:untested, `min_size_neg_3p5`:untested, `min_size_neg_4`:untested, `min_size_neg_40`:untested, `min_size_neg_48`:untested, `min_size_neg_4_5`:untested, `min_size_neg_5`:untested, `min_size_neg_56`:untested, `min_size_neg_5_6`:untested, `min_size_neg_6`:untested, `min_size_neg_64`:untested, `min_size_neg_7`:untested, `min_size_neg_72`:untested, `min_size_neg_8`:untested, `min_size_neg_80`:untested, `min_size_neg_9`:untested, `min_size_neg_96`:untested, `min_size_neg_full`:untested, `min_size_neg_px`:untested, `min_size_px`:untested, `min_value`:untested, `min_w_0`:approximated, `min_w_0p5`:approximated, `min_w_1`:approximated, `min_w_10`:approximated, `min_w_11`:approximated, `min_w_112`:approximated, `min_w_12`:approximated, `min_w_128`:approximated, `min_w_16`:approximated, `min_w_1_12`:approximated, `min_w_1_2`:approximated, `min_w_1_3`:approximated, `min_w_1_4`:approximated, `min_w_1_5`:approximated, `min_w_1_6`:approximated, `min_w_1p5`:approximated, `min_w_2`:approximated, `min_w_20`:approximated, `min_w_24`:approximated, `min_w_2_3`:approximated, `min_w_2_4`:approximated, `min_w_2_5`:approximated, `min_w_2p5`:approximated, `min_w_3`:approximated, `min_w_32`:approximated, `min_w_3_4`:approximated, `min_w_3_5`:approximated, `min_w_3p5`:approximated, `min_w_4`:approximated, `min_w_40`:approximated, `min_w_48`:approximated, `min_w_4_5`:approximated, `min_w_5`:approximated, `min_w_56`:approximated, `min_w_5_6`:approximated, `min_w_6`:approximated, `min_w_64`:approximated, `min_w_7`:approximated, `min_w_72`:approximated, `min_w_8`:approximated, `min_w_80`:approximated, `min_w_9`:approximated, `min_w_96`:approximated, `min_w_auto`:approximated, `min_w_full`:approximated, `min_w_neg_0`:approximated, `min_w_neg_0p5`:approximated, `min_w_neg_1`:approximated, `min_w_neg_10`:approximated, `min_w_neg_11`:approximated, `min_w_neg_112`:approximated, `min_w_neg_12`:approximated, `min_w_neg_128`:approximated, `min_w_neg_16`:approximated, `min_w_neg_1_12`:approximated, `min_w_neg_1_2`:approximated, `min_w_neg_1_3`:approximated, `min_w_neg_1_4`:approximated, `min_w_neg_1_5`:approximated, `min_w_neg_1_6`:approximated, `min_w_neg_1p5`:approximated, `min_w_neg_2`:approximated, `min_w_neg_20`:approximated, `min_w_neg_24`:approximated, `min_w_neg_2_3`:approximated, `min_w_neg_2_4`:approximated, `min_w_neg_2_5`:approximated, `min_w_neg_2p5`:approximated, `min_w_neg_3`:approximated, `min_w_neg_32`:approximated, `min_w_neg_3_4`:approximated, `min_w_neg_3_5`:approximated, `min_w_neg_3p5`:approximated, `min_w_neg_4`:approximated, `min_w_neg_40`:approximated, `min_w_neg_48`:approximated, `min_w_neg_4_5`:approximated, `min_w_neg_5`:approximated, `min_w_neg_56`:approximated, `min_w_neg_5_6`:approximated, `min_w_neg_6`:approximated, `min_w_neg_64`:approximated, `min_w_neg_7`:approximated, `min_w_neg_72`:approximated, `min_w_neg_8`:approximated, `min_w_neg_80`:approximated, `min_w_neg_9`:approximated, `min_w_neg_96`:approximated, `min_w_neg_full`:approximated, `min_w_neg_px`:approximated, `min_w_px`:approximated, `minimize_window`:untested, `ml_0`:approximated, `ml_0p5`:untested, `ml_1`:approximated, `ml_10`:approximated, `ml_11`:approximated, `ml_112`:approximated, `ml_12`:approximated, `ml_128`:approximated, `ml_16`:approximated, `ml_1_12`:untested, `ml_1_2`:untested, `ml_1_3`:untested, `ml_1_4`:untested, `ml_1_5`:untested, `ml_1_6`:untested, `ml_1p5`:untested, `ml_2`:approximated, `ml_20`:approximated, `ml_24`:approximated, `ml_2_3`:untested, `ml_2_4`:untested, `ml_2_5`:untested, `ml_2p5`:untested, `ml_3`:approximated, `ml_32`:approximated, `ml_3_4`:untested, `ml_3_5`:untested, `ml_3p5`:untested, `ml_4`:approximated, `ml_40`:approximated, `ml_48`:approximated, `ml_4_5`:untested, `ml_5`:approximated, `ml_56`:approximated, `ml_5_6`:untested, `ml_6`:approximated, `ml_64`:approximated, `ml_7`:approximated, `ml_72`:approximated, `ml_8`:approximated, `ml_80`:approximated, `ml_9`:approximated, `ml_96`:approximated, `ml_auto`:untested, `ml_full`:untested, `ml_neg_0`:untested, `ml_neg_0p5`:untested, `ml_neg_1`:untested, `ml_neg_10`:untested, `ml_neg_11`:untested, `ml_neg_112`:untested, `ml_neg_12`:untested, `ml_neg_128`:untested, `ml_neg_16`:untested, `ml_neg_1_12`:untested, `ml_neg_1_2`:untested, `ml_neg_1_3`:untested, `ml_neg_1_4`:untested, `ml_neg_1_5`:untested, `ml_neg_1_6`:untested, `ml_neg_1p5`:untested, `ml_neg_2`:untested, `ml_neg_20`:untested, `ml_neg_24`:untested, `ml_neg_2_3`:untested, `ml_neg_2_4`:untested, `ml_neg_2_5`:untested, `ml_neg_2p5`:untested, `ml_neg_3`:untested, `ml_neg_32`:untested, `ml_neg_3_4`:untested, `ml_neg_3_5`:untested, `ml_neg_3p5`:untested, `ml_neg_4`:untested, `ml_neg_40`:untested, `ml_neg_48`:untested, `ml_neg_4_5`:untested, `ml_neg_5`:untested, `ml_neg_56`:untested, `ml_neg_5_6`:untested, `ml_neg_6`:untested, `ml_neg_64`:untested, `ml_neg_7`:untested, `ml_neg_72`:untested, `ml_neg_8`:untested, `ml_neg_80`:untested, `ml_neg_9`:untested, `ml_neg_96`:untested, `ml_neg_full`:untested, `ml_neg_px`:untested, `ml_px`:untested, `mod`:untested, `modal`:untested, `modifiers`:untested, `mono`:untested, `mono_md`:untested, `month`:untested, `month_days`:untested, `mouse_button`:untested, `mouse_position`:untested, `movable`:untested, `mr_0`:approximated, `mr_0p5`:untested, `mr_1`:approximated, `mr_10`:approximated, `mr_11`:approximated, `mr_112`:approximated, `mr_12`:approximated, `mr_128`:approximated, `mr_16`:approximated, `mr_1_12`:untested, `mr_1_2`:untested, `mr_1_3`:untested, `mr_1_4`:untested, `mr_1_5`:untested, `mr_1_6`:untested, `mr_1p5`:untested, `mr_2`:approximated, `mr_20`:approximated, `mr_24`:approximated, `mr_2_3`:untested, `mr_2_4`:untested, `mr_2_5`:untested, `mr_2p5`:untested, `mr_3`:approximated, `mr_32`:approximated, `mr_3_4`:untested, `mr_3_5`:untested, `mr_3p5`:untested, `mr_4`:approximated, `mr_40`:approximated, `mr_48`:approximated, `mr_4_5`:untested, `mr_5`:approximated, `mr_56`:approximated, `mr_5_6`:untested, `mr_6`:approximated, `mr_64`:approximated, `mr_7`:approximated, `mr_72`:approximated, `mr_8`:approximated, `mr_80`:approximated, `mr_9`:approximated, `mr_96`:approximated, `mr_auto`:untested, `mr_full`:untested, `mr_neg_0`:untested, `mr_neg_0p5`:untested, `mr_neg_1`:untested, `mr_neg_10`:untested, `mr_neg_11`:untested, `mr_neg_112`:untested, `mr_neg_12`:untested, `mr_neg_128`:untested, `mr_neg_16`:untested, `mr_neg_1_12`:untested, `mr_neg_1_2`:untested, `mr_neg_1_3`:untested, `mr_neg_1_4`:untested, `mr_neg_1_5`:untested, `mr_neg_1_6`:untested, `mr_neg_1p5`:untested, `mr_neg_2`:untested, `mr_neg_20`:untested, `mr_neg_24`:untested, `mr_neg_2_3`:untested, `mr_neg_2_4`:untested, `mr_neg_2_5`:untested, `mr_neg_2p5`:untested, `mr_neg_3`:untested, `mr_neg_32`:untested, `mr_neg_3_4`:untested, `mr_neg_3_5`:untested, `mr_neg_3p5`:untested, `mr_neg_4`:untested, `mr_neg_40`:untested, `mr_neg_48`:untested, `mr_neg_4_5`:untested, `mr_neg_5`:untested, `mr_neg_56`:untested, `mr_neg_5_6`:untested, `mr_neg_6`:untested, `mr_neg_64`:untested, `mr_neg_7`:untested, `mr_neg_72`:untested, `mr_neg_8`:untested, `mr_neg_80`:untested, `mr_neg_9`:untested, `mr_neg_96`:untested, `mr_neg_full`:untested, `mr_neg_px`:untested, `mr_px`:untested, `mt_0`:approximated, `mt_0p5`:untested, `mt_1`:approximated, `mt_10`:approximated, `mt_11`:approximated, `mt_112`:approximated, `mt_12`:approximated, `mt_128`:approximated, `mt_16`:approximated, `mt_1_12`:untested, `mt_1_2`:untested, `mt_1_3`:untested, `mt_1_4`:untested, `mt_1_5`:untested, `mt_1_6`:untested, `mt_1p5`:untested, `mt_2`:approximated, `mt_20`:approximated, `mt_24`:approximated, `mt_2_3`:untested, `mt_2_4`:untested, `mt_2_5`:untested, `mt_2p5`:untested, `mt_3`:approximated, `mt_32`:approximated, `mt_3_4`:untested, `mt_3_5`:untested, `mt_3p5`:untested, `mt_4`:approximated, `mt_40`:approximated, `mt_48`:approximated, `mt_4_5`:untested, `mt_5`:approximated, `mt_56`:approximated, `mt_5_6`:untested, `mt_6`:approximated, `mt_64`:approximated, `mt_7`:approximated, `mt_72`:approximated, `mt_8`:approximated, `mt_80`:approximated, `mt_9`:approximated, `mt_96`:approximated, `mt_auto`:untested, `mt_full`:untested, `mt_neg_0`:untested, `mt_neg_0p5`:untested, `mt_neg_1`:untested, `mt_neg_10`:untested, `mt_neg_11`:untested, `mt_neg_112`:untested, `mt_neg_12`:untested, `mt_neg_128`:untested, `mt_neg_16`:untested, `mt_neg_1_12`:untested, `mt_neg_1_2`:untested, `mt_neg_1_3`:untested, `mt_neg_1_4`:untested, `mt_neg_1_5`:untested, `mt_neg_1_6`:untested, `mt_neg_1p5`:untested, `mt_neg_2`:untested, `mt_neg_20`:untested, `mt_neg_24`:untested, `mt_neg_2_3`:untested, `mt_neg_2_4`:untested, `mt_neg_2_5`:untested, `mt_neg_2p5`:untested, `mt_neg_3`:untested, `mt_neg_32`:untested, `mt_neg_3_4`:untested, `mt_neg_3_5`:untested, `mt_neg_3p5`:untested, `mt_neg_4`:untested, `mt_neg_40`:untested, `mt_neg_48`:untested, `mt_neg_4_5`:untested, `mt_neg_5`:untested, `mt_neg_56`:untested, `mt_neg_5_6`:untested, `mt_neg_6`:untested, `mt_neg_64`:untested, `mt_neg_7`:untested, `mt_neg_72`:untested, `mt_neg_8`:untested, `mt_neg_80`:untested, `mt_neg_9`:untested, `mt_neg_96`:untested, `mt_neg_full`:untested, `mt_neg_px`:untested, `mt_px`:untested, `mx_0`:approximated, `mx_0p5`:untested, `mx_1`:approximated, `mx_10`:approximated, `mx_11`:approximated, `mx_112`:approximated, `mx_12`:approximated, `mx_128`:approximated, `mx_16`:approximated, `mx_1_12`:untested, `mx_1_2`:untested, `mx_1_3`:untested, `mx_1_4`:untested, `mx_1_5`:untested, `mx_1_6`:untested, `mx_1p5`:untested, `mx_2`:approximated, `mx_20`:approximated, `mx_24`:approximated, `mx_2_3`:untested, `mx_2_4`:untested, `mx_2_5`:untested, `mx_2p5`:untested, `mx_3`:approximated, `mx_32`:approximated, `mx_3_4`:untested, `mx_3_5`:untested, `mx_3p5`:untested, `mx_4`:approximated, `mx_40`:approximated, `mx_48`:approximated, `mx_4_5`:untested, `mx_5`:approximated, `mx_56`:approximated, `mx_5_6`:untested, `mx_6`:approximated, `mx_64`:approximated, `mx_7`:approximated, `mx_72`:approximated, `mx_8`:approximated, `mx_80`:approximated, `mx_9`:approximated, `mx_96`:approximated, `mx_auto`:untested, `mx_full`:untested, `mx_neg_0`:untested, `mx_neg_0p5`:untested, `mx_neg_1`:untested, `mx_neg_10`:untested, `mx_neg_11`:untested, `mx_neg_112`:untested, `mx_neg_12`:untested, `mx_neg_128`:untested, `mx_neg_16`:untested, `mx_neg_1_12`:untested, `mx_neg_1_2`:untested, `mx_neg_1_3`:untested, `mx_neg_1_4`:untested, `mx_neg_1_5`:untested, `mx_neg_1_6`:untested, `mx_neg_1p5`:untested, `mx_neg_2`:untested, `mx_neg_20`:untested, `mx_neg_24`:untested, `mx_neg_2_3`:untested, `mx_neg_2_4`:untested, `mx_neg_2_5`:untested, `mx_neg_2p5`:untested, `mx_neg_3`:untested, `mx_neg_32`:untested, `mx_neg_3_4`:untested, `mx_neg_3_5`:untested, `mx_neg_3p5`:untested, `mx_neg_4`:untested, `mx_neg_40`:untested, `mx_neg_48`:untested, `mx_neg_4_5`:untested, `mx_neg_5`:untested, `mx_neg_56`:untested, `mx_neg_5_6`:untested, `mx_neg_6`:untested, `mx_neg_64`:untested, `mx_neg_7`:untested, `mx_neg_72`:untested, `mx_neg_8`:untested, `mx_neg_80`:untested, `mx_neg_9`:untested, `mx_neg_96`:untested, `mx_neg_full`:untested, `mx_neg_px`:untested, `mx_px`:untested, `my_0`:approximated, `my_0p5`:untested, `my_1`:approximated, `my_10`:approximated, `my_11`:approximated, `my_112`:approximated, `my_12`:approximated, `my_128`:approximated, `my_16`:approximated, `my_1_12`:untested, `my_1_2`:untested, `my_1_3`:untested, `my_1_4`:untested, `my_1_5`:untested, `my_1_6`:untested, `my_1p5`:untested, `my_2`:approximated, `my_20`:approximated, `my_24`:approximated, `my_2_3`:untested, `my_2_4`:untested, `my_2_5`:untested, `my_2p5`:untested, `my_3`:approximated, `my_32`:approximated, `my_3_4`:untested, `my_3_5`:untested, `my_3p5`:untested, `my_4`:approximated, `my_40`:approximated, `my_48`:approximated, `my_4_5`:untested, `my_5`:approximated, `my_56`:approximated, `my_5_6`:untested, `my_6`:approximated, `my_64`:approximated, `my_7`:approximated, `my_72`:approximated, `my_8`:approximated, `my_80`:approximated, `my_9`:approximated, `my_96`:approximated, `my_auto`:untested, `my_full`:untested, `my_neg_0`:untested, `my_neg_0p5`:untested, `my_neg_1`:untested, `my_neg_10`:untested, `my_neg_11`:untested, `my_neg_112`:untested, `my_neg_12`:untested, `my_neg_128`:untested, `my_neg_16`:untested, `my_neg_1_12`:untested, `my_neg_1_2`:untested, `my_neg_1_3`:untested, `my_neg_1_4`:untested, `my_neg_1_5`:untested, `my_neg_1_6`:untested, `my_neg_1p5`:untested, `my_neg_2`:untested, `my_neg_20`:untested, `my_neg_24`:untested, `my_neg_2_3`:untested, `my_neg_2_4`:untested, `my_neg_2_5`:untested, `my_neg_2p5`:untested, `my_neg_3`:untested, `my_neg_32`:untested, `my_neg_3_4`:untested, `my_neg_3_5`:untested, `my_neg_3p5`:untested, `my_neg_4`:untested, `my_neg_40`:untested, `my_neg_48`:untested, `my_neg_4_5`:untested, `my_neg_5`:untested, `my_neg_56`:untested, `my_neg_5_6`:untested, `my_neg_6`:untested, `my_neg_64`:untested, `my_neg_7`:untested, `my_neg_72`:untested, `my_neg_8`:untested, `my_neg_80`:untested, `my_neg_9`:untested, `my_neg_96`:untested, `my_neg_full`:untested, `my_neg_px`:untested, `my_px`:untested, `name`:untested, `named`:untested, `next_month`:untested, `node`:untested, `none`:untested, `not_italic`:untested, `on_change`:unsupported, `on_confirm`:unsupported, `on_dismiss`:unsupported, `on_drop`:unsupported, `on_item_click`:unsupported, `on_item_secondary_click`:unsupported, `on_key_up`:unsupported, `on_link_click`:unsupported, `on_modifiers_changed`:unsupported, `on_open_change`:unsupported, `on_pinch`:unsupported, `on_resize`:unsupported, `on_selection_change`:unsupported, `on_step`:unsupported, `on_token_click`:unsupported, `on_token_hover`:unsupported, `on_window_mouse_up`:unsupported, `open_delay`:untested, `open_dialog`:untested, `open_sheet`:untested, `open_sheet_at`:untested, `overflow_scroll`:approximated, `overflow_scrollbar`:approximated, `overflow_x_hidden`:approximated, `overflow_y_hidden`:approximated, `overlay_closable`:untested, `owner`:untested, `p_0`:approximated, `p_0p5`:untested, `p_1`:approximated, `p_10`:approximated, `p_11`:approximated, `p_112`:approximated, `p_12`:approximated, `p_128`:approximated, `p_16`:approximated, `p_1_12`:untested, `p_1_2`:untested, `p_1_3`:untested, `p_1_4`:untested, `p_1_5`:untested, `p_1_6`:untested, `p_1p5`:untested, `p_2`:approximated, `p_20`:approximated, `p_24`:approximated, `p_2_3`:untested, `p_2_4`:untested, `p_2_5`:untested, `p_2p5`:untested, `p_3`:approximated, `p_32`:approximated, `p_3_4`:untested, `p_3_5`:untested, `p_3p5`:untested, `p_4`:approximated, `p_40`:approximated, `p_48`:approximated, `p_4_5`:untested, `p_5`:approximated, `p_56`:approximated, `p_5_6`:untested, `p_6`:approximated, `p_64`:approximated, `p_7`:approximated, `p_72`:approximated, `p_8`:approximated, `p_80`:approximated, `p_9`:approximated, `p_96`:approximated, `p_full`:untested, `p_neg_0`:untested, `p_neg_0p5`:untested, `p_neg_1`:untested, `p_neg_10`:untested, `p_neg_11`:untested, `p_neg_112`:untested, `p_neg_12`:untested, `p_neg_128`:untested, `p_neg_16`:untested, `p_neg_1_12`:untested, `p_neg_1_2`:untested, `p_neg_1_3`:untested, `p_neg_1_4`:untested, `p_neg_1_5`:untested, `p_neg_1_6`:untested, `p_neg_1p5`:untested, `p_neg_2`:untested, `p_neg_20`:untested, `p_neg_24`:untested, `p_neg_2_3`:untested, `p_neg_2_4`:untested, `p_neg_2_5`:untested, `p_neg_2p5`:untested, `p_neg_3`:untested, `p_neg_32`:untested, `p_neg_3_4`:untested, `p_neg_3_5`:untested, `p_neg_3p5`:untested, `p_neg_4`:untested, `p_neg_40`:untested, `p_neg_48`:untested, `p_neg_4_5`:untested, `p_neg_5`:untested, `p_neg_56`:untested, `p_neg_5_6`:untested, `p_neg_6`:untested, `p_neg_64`:untested, `p_neg_7`:untested, `p_neg_72`:untested, `p_neg_8`:untested, `p_neg_80`:untested, `p_neg_9`:untested, `p_neg_96`:untested, `p_neg_full`:untested, `p_neg_px`:untested, `p_px`:untested, `pane`:untested, `pane_name`:untested, `panel`:same, `panels`:untested, `panes`:untested, `pb_0`:approximated, `pb_0p5`:untested, `pb_1`:approximated, `pb_10`:approximated, `pb_11`:approximated, `pb_112`:approximated, `pb_12`:approximated, `pb_128`:approximated, `pb_16`:approximated, `pb_1_12`:untested, `pb_1_2`:untested, `pb_1_3`:untested, `pb_1_4`:untested, `pb_1_5`:untested, `pb_1_6`:untested, `pb_1p5`:untested, `pb_2`:approximated, `pb_20`:approximated, `pb_24`:approximated, `pb_2_3`:untested, `pb_2_4`:untested, `pb_2_5`:untested, `pb_2p5`:untested, `pb_3`:approximated, `pb_32`:approximated, `pb_3_4`:untested, `pb_3_5`:untested, `pb_3p5`:untested, `pb_4`:approximated, `pb_40`:approximated, `pb_48`:approximated, `pb_4_5`:untested, `pb_5`:approximated, `pb_56`:approximated, `pb_5_6`:untested, `pb_6`:approximated, `pb_64`:approximated, `pb_7`:approximated, `pb_72`:approximated, `pb_8`:approximated, `pb_80`:approximated, `pb_9`:approximated, `pb_96`:approximated, `pb_full`:untested, `pb_neg_0`:untested, `pb_neg_0p5`:untested, `pb_neg_1`:untested, `pb_neg_10`:untested, `pb_neg_11`:untested, `pb_neg_112`:untested, `pb_neg_12`:untested, `pb_neg_128`:untested, `pb_neg_16`:untested, `pb_neg_1_12`:untested, `pb_neg_1_2`:untested, `pb_neg_1_3`:untested, `pb_neg_1_4`:untested, `pb_neg_1_5`:untested, `pb_neg_1_6`:untested, `pb_neg_1p5`:untested, `pb_neg_2`:untested, `pb_neg_20`:untested, `pb_neg_24`:untested, `pb_neg_2_3`:untested, `pb_neg_2_4`:untested, `pb_neg_2_5`:untested, `pb_neg_2p5`:untested, `pb_neg_3`:untested, `pb_neg_32`:untested, `pb_neg_3_4`:untested, `pb_neg_3_5`:untested, `pb_neg_3p5`:untested, `pb_neg_4`:untested, `pb_neg_40`:untested, `pb_neg_48`:untested, `pb_neg_4_5`:untested, `pb_neg_5`:untested, `pb_neg_56`:untested, `pb_neg_5_6`:untested, `pb_neg_6`:untested, `pb_neg_64`:untested, `pb_neg_7`:untested, `pb_neg_72`:untested, `pb_neg_8`:untested, `pb_neg_80`:untested, `pb_neg_9`:untested, `pb_neg_96`:untested, `pb_neg_full`:untested, `pb_neg_px`:untested, `pb_px`:untested, `period`:untested, `phase`:untested, `pinned`:untested, `pl_0`:approximated, `pl_0p5`:untested, `pl_1`:approximated, `pl_10`:approximated, `pl_11`:approximated, `pl_112`:approximated, `pl_12`:approximated, `pl_128`:approximated, `pl_16`:approximated, `pl_1_12`:untested, `pl_1_2`:untested, `pl_1_3`:untested, `pl_1_4`:untested, `pl_1_5`:untested, `pl_1_6`:untested, `pl_1p5`:untested, `pl_2`:approximated, `pl_20`:approximated, `pl_24`:approximated, `pl_2_3`:untested, `pl_2_4`:untested, `pl_2_5`:untested, `pl_2p5`:untested, `pl_3`:approximated, `pl_32`:approximated, `pl_3_4`:untested, `pl_3_5`:untested, `pl_3p5`:untested, `pl_4`:approximated, `pl_40`:approximated, `pl_48`:approximated, `pl_4_5`:untested, `pl_5`:approximated, `pl_56`:approximated, `pl_5_6`:untested, `pl_6`:approximated, `pl_64`:approximated, `pl_7`:approximated, `pl_72`:approximated, `pl_8`:approximated, `pl_80`:approximated, `pl_9`:approximated, `pl_96`:approximated, `pl_full`:untested, `pl_neg_0`:untested, `pl_neg_0p5`:untested, `pl_neg_1`:untested, `pl_neg_10`:untested, `pl_neg_11`:untested, `pl_neg_112`:untested, `pl_neg_12`:untested, `pl_neg_128`:untested, `pl_neg_16`:untested, `pl_neg_1_12`:untested, `pl_neg_1_2`:untested, `pl_neg_1_3`:untested, `pl_neg_1_4`:untested, `pl_neg_1_5`:untested, `pl_neg_1_6`:untested, `pl_neg_1p5`:untested, `pl_neg_2`:untested, `pl_neg_20`:untested, `pl_neg_24`:untested, `pl_neg_2_3`:untested, `pl_neg_2_4`:untested, `pl_neg_2_5`:untested, `pl_neg_2p5`:untested, `pl_neg_3`:untested, `pl_neg_32`:untested, `pl_neg_3_4`:untested, `pl_neg_3_5`:untested, `pl_neg_3p5`:untested, `pl_neg_4`:untested, `pl_neg_40`:untested, `pl_neg_48`:untested, `pl_neg_4_5`:untested, `pl_neg_5`:untested, `pl_neg_56`:untested, `pl_neg_5_6`:untested, `pl_neg_6`:untested, `pl_neg_64`:untested, `pl_neg_7`:untested, `pl_neg_72`:untested, `pl_neg_8`:untested, `pl_neg_80`:untested, `pl_neg_9`:untested, `pl_neg_96`:untested, `pl_neg_full`:untested, `pl_neg_px`:untested, `pl_px`:untested, `placement`:untested, `platform`:untested, `position`:untested, `pr_0`:approximated, `pr_0p5`:untested, `pr_1`:approximated, `pr_10`:approximated, `pr_11`:approximated, `pr_112`:approximated, `pr_12`:approximated, `pr_128`:approximated, `pr_16`:approximated, `pr_1_12`:untested, `pr_1_2`:untested, `pr_1_3`:untested, `pr_1_4`:untested, `pr_1_5`:untested, `pr_1_6`:untested, `pr_1p5`:untested, `pr_2`:approximated, `pr_20`:approximated, `pr_24`:approximated, `pr_2_3`:untested, `pr_2_4`:untested, `pr_2_5`:untested, `pr_2p5`:untested, `pr_3`:approximated, `pr_32`:approximated, `pr_3_4`:untested, `pr_3_5`:untested, `pr_3p5`:untested, `pr_4`:approximated, `pr_40`:approximated, `pr_48`:approximated, `pr_4_5`:untested, `pr_5`:approximated, `pr_56`:approximated, `pr_5_6`:untested, `pr_6`:approximated, `pr_64`:approximated, `pr_7`:approximated, `pr_72`:approximated, `pr_8`:approximated, `pr_80`:approximated, `pr_9`:approximated, `pr_96`:approximated, `pr_full`:untested, `pr_neg_0`:untested, `pr_neg_0p5`:untested, `pr_neg_1`:untested, `pr_neg_10`:untested, `pr_neg_11`:untested, `pr_neg_112`:untested, `pr_neg_12`:untested, `pr_neg_128`:untested, `pr_neg_16`:untested, `pr_neg_1_12`:untested, `pr_neg_1_2`:untested, `pr_neg_1_3`:untested, `pr_neg_1_4`:untested, `pr_neg_1_5`:untested, `pr_neg_1_6`:untested, `pr_neg_1p5`:untested, `pr_neg_2`:untested, `pr_neg_20`:untested, `pr_neg_24`:untested, `pr_neg_2_3`:untested, `pr_neg_2_4`:untested, `pr_neg_2_5`:untested, `pr_neg_2p5`:untested, `pr_neg_3`:untested, `pr_neg_32`:untested, `pr_neg_3_4`:untested, `pr_neg_3_5`:untested, `pr_neg_3p5`:untested, `pr_neg_4`:untested, `pr_neg_40`:untested, `pr_neg_48`:untested, `pr_neg_4_5`:untested, `pr_neg_5`:untested, `pr_neg_56`:untested, `pr_neg_5_6`:untested, `pr_neg_6`:untested, `pr_neg_64`:untested, `pr_neg_7`:untested, `pr_neg_72`:untested, `pr_neg_8`:untested, `pr_neg_80`:untested, `pr_neg_9`:untested, `pr_neg_96`:untested, `pr_neg_full`:untested, `pr_neg_px`:untested, `pr_px`:untested, `pressed`:untested, `pressed_button`:untested, `prev_month`:untested, `program`:untested, `program_background`:untested, `propagate`:approximated, `props`:untested, `pt_0`:approximated, `pt_0p5`:untested, `pt_1`:approximated, `pt_10`:approximated, `pt_11`:approximated, `pt_112`:approximated, `pt_12`:approximated, `pt_128`:approximated, `pt_16`:approximated, `pt_1_12`:untested, `pt_1_2`:untested, `pt_1_3`:untested, `pt_1_4`:untested, `pt_1_5`:untested, `pt_1_6`:untested, `pt_1p5`:untested, `pt_2`:approximated, `pt_20`:approximated, `pt_24`:approximated, `pt_2_3`:untested, `pt_2_4`:untested, `pt_2_5`:untested, `pt_2p5`:untested, `pt_3`:approximated, `pt_32`:approximated, `pt_3_4`:untested, `pt_3_5`:untested, `pt_3p5`:untested, `pt_4`:approximated, `pt_40`:approximated, `pt_48`:approximated, `pt_4_5`:untested, `pt_5`:approximated, `pt_56`:approximated, `pt_5_6`:untested, `pt_6`:approximated, `pt_64`:approximated, `pt_7`:approximated, `pt_72`:approximated, `pt_8`:approximated, `pt_80`:approximated, `pt_9`:approximated, `pt_96`:approximated, `pt_full`:untested, `pt_neg_0`:untested, `pt_neg_0p5`:untested, `pt_neg_1`:untested, `pt_neg_10`:untested, `pt_neg_11`:untested, `pt_neg_112`:untested, `pt_neg_12`:untested, `pt_neg_128`:untested, `pt_neg_16`:untested, `pt_neg_1_12`:untested, `pt_neg_1_2`:untested, `pt_neg_1_3`:untested, `pt_neg_1_4`:untested, `pt_neg_1_5`:untested, `pt_neg_1_6`:untested, `pt_neg_1p5`:untested, `pt_neg_2`:untested, `pt_neg_20`:untested, `pt_neg_24`:untested, `pt_neg_2_3`:untested, `pt_neg_2_4`:untested, `pt_neg_2_5`:untested, `pt_neg_2p5`:untested, `pt_neg_3`:untested, `pt_neg_32`:untested, `pt_neg_3_4`:untested, `pt_neg_3_5`:untested, `pt_neg_3p5`:untested, `pt_neg_4`:untested, `pt_neg_40`:untested, `pt_neg_48`:untested, `pt_neg_4_5`:untested, `pt_neg_5`:untested, `pt_neg_56`:untested, `pt_neg_5_6`:untested, `pt_neg_6`:untested, `pt_neg_64`:untested, `pt_neg_7`:untested, `pt_neg_72`:untested, `pt_neg_8`:untested, `pt_neg_80`:untested, `pt_neg_9`:untested, `pt_neg_96`:untested, `pt_neg_full`:untested, `pt_neg_px`:untested, `pt_px`:untested, `push_toast`:untested, `px_0`:approximated, `px_0p5`:untested, `px_1`:approximated, `px_10`:approximated, `px_11`:approximated, `px_112`:approximated, `px_12`:approximated, `px_128`:approximated, `px_16`:approximated, `px_1_12`:untested, `px_1_2`:untested, `px_1_3`:untested, `px_1_4`:untested, `px_1_5`:untested, `px_1_6`:untested, `px_1p5`:untested, `px_2`:approximated, `px_20`:approximated, `px_24`:approximated, `px_2_3`:untested, `px_2_4`:untested, `px_2_5`:untested, `px_2p5`:untested, `px_3`:approximated, `px_32`:approximated, `px_3_4`:untested, `px_3_5`:untested, `px_3p5`:untested, `px_4`:approximated, `px_40`:approximated, `px_48`:approximated, `px_4_5`:untested, `px_5`:approximated, `px_56`:approximated, `px_5_6`:untested, `px_6`:approximated, `px_64`:approximated, `px_7`:approximated, `px_72`:approximated, `px_8`:approximated, `px_80`:approximated, `px_9`:approximated, `px_96`:approximated, `px_full`:untested, `px_neg_0`:untested, `px_neg_0p5`:untested, `px_neg_1`:untested, `px_neg_10`:untested, `px_neg_11`:untested, `px_neg_112`:untested, `px_neg_12`:untested, `px_neg_128`:untested, `px_neg_16`:untested, `px_neg_1_12`:untested, `px_neg_1_2`:untested, `px_neg_1_3`:untested, `px_neg_1_4`:untested, `px_neg_1_5`:untested, `px_neg_1_6`:untested, `px_neg_1p5`:untested, `px_neg_2`:untested, `px_neg_20`:untested, `px_neg_24`:untested, `px_neg_2_3`:untested, `px_neg_2_4`:untested, `px_neg_2_5`:untested, `px_neg_2p5`:untested, `px_neg_3`:untested, `px_neg_32`:untested, `px_neg_3_4`:untested, `px_neg_3_5`:untested, `px_neg_3p5`:untested, `px_neg_4`:untested, `px_neg_40`:untested, `px_neg_48`:untested, `px_neg_4_5`:untested, `px_neg_5`:untested, `px_neg_56`:untested, `px_neg_5_6`:untested, `px_neg_6`:untested, `px_neg_64`:untested, `px_neg_7`:untested, `px_neg_72`:untested, `px_neg_8`:untested, `px_neg_80`:untested, `px_neg_9`:untested, `px_neg_96`:untested, `px_neg_full`:untested, `px_neg_px`:untested, `px_px`:untested, `py_0`:approximated, `py_0p5`:untested, `py_1`:approximated, `py_10`:approximated, `py_11`:approximated, `py_112`:approximated, `py_12`:approximated, `py_128`:approximated, `py_16`:approximated, `py_1_12`:untested, `py_1_2`:untested, `py_1_3`:untested, `py_1_4`:untested, `py_1_5`:untested, `py_1_6`:untested, `py_1p5`:untested, `py_2`:approximated, `py_20`:approximated, `py_24`:approximated, `py_2_3`:untested, `py_2_4`:untested, `py_2_5`:untested, `py_2p5`:untested, `py_3`:approximated, `py_32`:approximated, `py_3_4`:untested, `py_3_5`:untested, `py_3p5`:untested, `py_4`:approximated, `py_40`:approximated, `py_48`:approximated, `py_4_5`:untested, `py_5`:approximated, `py_56`:approximated, `py_5_6`:untested, `py_6`:approximated, `py_64`:approximated, `py_7`:approximated, `py_72`:approximated, `py_8`:approximated, `py_80`:approximated, `py_9`:approximated, `py_96`:approximated, `py_full`:untested, `py_neg_0`:untested, `py_neg_0p5`:untested, `py_neg_1`:untested, `py_neg_10`:untested, `py_neg_11`:untested, `py_neg_112`:untested, `py_neg_12`:untested, `py_neg_128`:untested, `py_neg_16`:untested, `py_neg_1_12`:untested, `py_neg_1_2`:untested, `py_neg_1_3`:untested, `py_neg_1_4`:untested, `py_neg_1_5`:untested, `py_neg_1_6`:untested, `py_neg_1p5`:untested, `py_neg_2`:untested, `py_neg_20`:untested, `py_neg_24`:untested, `py_neg_2_3`:untested, `py_neg_2_4`:untested, `py_neg_2_5`:untested, `py_neg_2p5`:untested, `py_neg_3`:untested, `py_neg_32`:untested, `py_neg_3_4`:untested, `py_neg_3_5`:untested, `py_neg_3p5`:untested, `py_neg_4`:untested, `py_neg_40`:untested, `py_neg_48`:untested, `py_neg_4_5`:untested, `py_neg_5`:untested, `py_neg_56`:untested, `py_neg_5_6`:untested, `py_neg_6`:untested, `py_neg_64`:untested, `py_neg_7`:untested, `py_neg_72`:untested, `py_neg_8`:untested, `py_neg_80`:untested, `py_neg_9`:untested, `py_neg_96`:untested, `py_neg_full`:untested, `py_neg_px`:untested, `py_px`:untested, `radius`:untested, `range`:untested, `range_style`:untested, `raw_html`:untested, `read`:untested, `read_from_clipboard`:approximated, `rem_size`:untested, `remove_dock`:untested, `remove_panel`:untested, `remove_toast`:untested, `replace_range_with_token`:untested, `replace_with_token`:untested, `resize_dock`:untested, `response`:untested, `right_0`:untested, `right_0p5`:untested, `right_1`:untested, `right_10`:untested, `right_11`:untested, `right_112`:untested, `right_12`:untested, `right_128`:untested, `right_16`:untested, `right_1_12`:untested, `right_1_2`:untested, `right_1_3`:untested, `right_1_4`:untested, `right_1_5`:untested, `right_1_6`:untested, `right_1p5`:untested, `right_2`:untested, `right_20`:untested, `right_24`:untested, `right_2_3`:untested, `right_2_4`:untested, `right_2_5`:untested, `right_2p5`:untested, `right_3`:untested, `right_32`:untested, `right_3_4`:untested, `right_3_5`:untested, `right_3p5`:untested, `right_4`:untested, `right_40`:untested, `right_48`:untested, `right_4_5`:untested, `right_5`:untested, `right_56`:untested, `right_5_6`:untested, `right_6`:untested, `right_64`:untested, `right_7`:untested, `right_72`:untested, `right_8`:untested, `right_80`:untested, `right_9`:untested, `right_96`:untested, `right_auto`:untested, `right_full`:untested, `right_neg_0`:untested, `right_neg_0p5`:untested, `right_neg_1`:untested, `right_neg_10`:untested, `right_neg_11`:untested, `right_neg_112`:untested, `right_neg_12`:untested, `right_neg_128`:untested, `right_neg_16`:untested, `right_neg_1_12`:untested, `right_neg_1_2`:untested, `right_neg_1_3`:untested, `right_neg_1_4`:untested, `right_neg_1_5`:untested, `right_neg_1_6`:untested, `right_neg_1p5`:untested, `right_neg_2`:untested, `right_neg_20`:untested, `right_neg_24`:untested, `right_neg_2_3`:untested, `right_neg_2_4`:untested, `right_neg_2_5`:untested, `right_neg_2p5`:untested, `right_neg_3`:untested, `right_neg_32`:untested, `right_neg_3_4`:untested, `right_neg_3_5`:untested, `right_neg_3p5`:untested, `right_neg_4`:untested, `right_neg_40`:untested, `right_neg_48`:untested, `right_neg_4_5`:untested, `right_neg_5`:untested, `right_neg_56`:untested, `right_neg_5_6`:untested, `right_neg_6`:untested, `right_neg_64`:untested, `right_neg_7`:untested, `right_neg_72`:untested, `right_neg_8`:untested, `right_neg_80`:untested, `right_neg_9`:untested, `right_neg_96`:untested, `right_neg_full`:untested, `right_neg_px`:untested, `right_px`:untested, `rounded_2xl`:approximated, `rounded_3xl`:approximated, `rounded_b`:approximated, `rounded_b_2xl`:approximated, `rounded_b_3xl`:approximated, `rounded_b_full`:approximated, `rounded_b_lg`:approximated, `rounded_b_md`:approximated, `rounded_b_none`:approximated, `rounded_b_sm`:approximated, `rounded_b_xl`:approximated, `rounded_b_xs`:approximated, `rounded_bl_2xl`:approximated, `rounded_bl_3xl`:approximated, `rounded_bl_full`:approximated, `rounded_bl_lg`:approximated, `rounded_bl_md`:approximated, `rounded_bl_none`:approximated, `rounded_bl_sm`:approximated, `rounded_bl_xl`:approximated, `rounded_bl_xs`:approximated, `rounded_br`:approximated, `rounded_br_2xl`:approximated, `rounded_br_3xl`:approximated, `rounded_br_full`:approximated, `rounded_br_lg`:approximated, `rounded_br_md`:approximated, `rounded_br_none`:approximated, `rounded_br_sm`:approximated, `rounded_br_xl`:approximated, `rounded_br_xs`:approximated, `rounded_l`:approximated, `rounded_l_2xl`:approximated, `rounded_l_3xl`:approximated, `rounded_l_full`:approximated, `rounded_l_lg`:approximated, `rounded_l_md`:approximated, `rounded_l_none`:approximated, `rounded_l_sm`:approximated, `rounded_l_xl`:approximated, `rounded_l_xs`:approximated, `rounded_lg`:approximated, `rounded_md`:approximated, `rounded_none`:approximated, `rounded_r`:approximated, `rounded_r_2xl`:approximated, `rounded_r_3xl`:approximated, `rounded_r_full`:approximated, `rounded_r_lg`:approximated, `rounded_r_md`:approximated, `rounded_r_none`:approximated, `rounded_r_sm`:approximated, `rounded_r_xl`:approximated, `rounded_r_xs`:approximated, `rounded_sm`:approximated, `rounded_t_2xl`:approximated, `rounded_t_3xl`:approximated, `rounded_t_full`:approximated, `rounded_t_lg`:approximated, `rounded_t_md`:approximated, `rounded_t_none`:approximated, `rounded_t_sm`:approximated, `rounded_t_xl`:approximated, `rounded_t_xs`:approximated, `rounded_tl`:approximated, `rounded_tl_2xl`:approximated, `rounded_tl_3xl`:approximated, `rounded_tl_full`:approximated, `rounded_tl_lg`:approximated, `rounded_tl_md`:approximated, `rounded_tl_none`:approximated, `rounded_tl_sm`:approximated, `rounded_tl_xl`:approximated, `rounded_tl_xs`:approximated, `rounded_tr`:approximated, `rounded_tr_2xl`:approximated, `rounded_tr_3xl`:approximated, `rounded_tr_full`:approximated, `rounded_tr_lg`:approximated, `rounded_tr_md`:approximated, `rounded_tr_none`:approximated, `rounded_tr_sm`:approximated, `rounded_tr_xl`:approximated, `rounded_tr_xs`:approximated, `rounded_xl`:approximated, `rounded_xs`:approximated, `row_count`:approximated, `row_end_auto`:approximated, `row_span_full`:approximated, `row_start_auto`:approximated, `sans`:untested, `scroll`:untested, `scroll_size`:untested, `scroll_to_bottom`:untested, `scrollable`:untested, `secondary`:untested, `select_tab`:untested, `selected`:approximated, `selected_range`:untested, `selection`:untested, `self_baseline`:approximated, `self_center`:approximated, `self_flex_end`:approximated, `self_flex_start`:approximated, `self_stretch`:approximated, `seq`:untested, `sessionStorage`:untested, `set_auto_grow`:untested, `set_dock_collapsible`:untested, `set_dock_size`:untested, `set_loading`:untested, `set_locked`:untested, `set_masked`:untested, `set_max`:untested, `set_min`:untested, `set_position`:untested, `set_props`:untested, `set_rem_size`:untested, `set_rows`:untested, `set_soft_wrap`:untested, `set_step`:untested, `set_tab_size`:untested, `settled`:untested, `settled_at`:untested, `shadow_2xl`:unsupported, `shadow_2xs`:unsupported, `shadow_lg`:unsupported, `shadow_md`:unsupported, `shadow_none`:unsupported, `shadow_sm`:unsupported, `shadow_xl`:unsupported, `shadow_xs`:unsupported, `shell`:untested, `size_0`:approximated, `size_0p5`:approximated, `size_1`:approximated, `size_10`:approximated, `size_11`:approximated, `size_112`:approximated, `size_12`:approximated, `size_128`:approximated, `size_16`:approximated, `size_1_12`:approximated, `size_1_2`:approximated, `size_1_3`:approximated, `size_1_4`:approximated, `size_1_5`:approximated, `size_1_6`:approximated, `size_1p5`:approximated, `size_2`:approximated, `size_20`:approximated, `size_24`:approximated, `size_2_3`:approximated, `size_2_4`:approximated, `size_2_5`:approximated, `size_2p5`:approximated, `size_3`:approximated, `size_32`:approximated, `size_3_4`:approximated, `size_3_5`:approximated, `size_3p5`:approximated, `size_4`:approximated, `size_40`:approximated, `size_48`:approximated, `size_4_5`:approximated, `size_5`:approximated, `size_56`:approximated, `size_5_6`:approximated, `size_6`:approximated, `size_64`:approximated, `size_7`:approximated, `size_72`:approximated, `size_8`:approximated, `size_80`:approximated, `size_9`:approximated, `size_96`:approximated, `size_auto`:approximated, `size_neg_0`:approximated, `size_neg_0p5`:approximated, `size_neg_1`:approximated, `size_neg_10`:approximated, `size_neg_11`:approximated, `size_neg_112`:approximated, `size_neg_12`:approximated, `size_neg_128`:approximated, `size_neg_16`:approximated, `size_neg_1_12`:approximated, `size_neg_1_2`:approximated, `size_neg_1_3`:approximated, `size_neg_1_4`:approximated, `size_neg_1_5`:approximated, `size_neg_1_6`:approximated, `size_neg_1p5`:approximated, `size_neg_2`:approximated, `size_neg_20`:approximated, `size_neg_24`:approximated, `size_neg_2_3`:approximated, `size_neg_2_4`:approximated, `size_neg_2_5`:approximated, `size_neg_2p5`:approximated, `size_neg_3`:approximated, `size_neg_32`:approximated, `size_neg_3_4`:approximated, `size_neg_3_5`:approximated, `size_neg_3p5`:approximated, `size_neg_4`:approximated, `size_neg_40`:approximated, `size_neg_48`:approximated, `size_neg_4_5`:approximated, `size_neg_5`:approximated, `size_neg_56`:approximated, `size_neg_5_6`:approximated, `size_neg_6`:approximated, `size_neg_64`:approximated, `size_neg_7`:approximated, `size_neg_72`:approximated, `size_neg_8`:approximated, `size_neg_80`:approximated, `size_neg_9`:approximated, `size_neg_96`:approximated, `size_neg_full`:approximated, `size_neg_px`:approximated, `size_px`:approximated, `size_range`:approximated, `source`:untested, `space_name`:untested, `spacing`:untested, `spring`:untested, `stderr`:untested, `stdout`:untested, `step_value`:untested, `tab`:untested, `tab_bar`:untested, `tab_index`:unsupported, `tab_name`:untested, `tab_stop`:untested, `terminal`:untested, `text`:untested, `text_2xl`:approximated, `text_3xl`:approximated, `text_base`:approximated, `text_bg`:approximated, `text_decoration_0`:approximated, `text_decoration_1`:approximated, `text_decoration_2`:approximated, `text_decoration_4`:approximated, `text_decoration_8`:approximated, `text_decoration_none`:approximated, `text_decoration_solid`:approximated, `text_decoration_wavy`:approximated, `text_ellipsis`:approximated, `text_ellipsis_middle`:approximated, `text_ellipsis_start`:approximated, `text_left`:approximated, `text_lg`:approximated, `text_sm`:approximated, `text_xl`:approximated, `text_xs`:approximated, `theme`:approximated, `tile`:untested, `timeout`:untested, `timer`:untested, `tint`:untested, `title`:untested, `to`:untested, `today`:untested, `toggle_dock`:untested, `toggle_fullscreen`:untested, `toggle_zoom`:untested, `token`:untested, `tokens`:untested, `top_0`:untested, `top_0p5`:untested, `top_1`:untested, `top_10`:untested, `top_11`:untested, `top_112`:untested, `top_12`:untested, `top_128`:untested, `top_16`:untested, `top_1_12`:untested, `top_1_2`:untested, `top_1_3`:untested, `top_1_4`:untested, `top_1_5`:untested, `top_1_6`:untested, `top_1p5`:untested, `top_2`:untested, `top_20`:untested, `top_24`:untested, `top_2_3`:untested, `top_2_4`:untested, `top_2_5`:untested, `top_2p5`:untested, `top_3`:untested, `top_32`:untested, `top_3_4`:untested, `top_3_5`:untested, `top_3p5`:untested, `top_4`:untested, `top_40`:untested, `top_48`:untested, `top_4_5`:untested, `top_5`:untested, `top_56`:untested, `top_5_6`:untested, `top_6`:untested, `top_64`:untested, `top_7`:untested, `top_72`:untested, `top_8`:untested, `top_80`:untested, `top_9`:untested, `top_96`:untested, `top_auto`:untested, `top_full`:untested, `top_neg_0`:untested, `top_neg_0p5`:untested, `top_neg_1`:untested, `top_neg_10`:untested, `top_neg_11`:untested, `top_neg_112`:untested, `top_neg_12`:untested, `top_neg_128`:untested, `top_neg_16`:untested, `top_neg_1_12`:untested, `top_neg_1_2`:untested, `top_neg_1_3`:untested, `top_neg_1_4`:untested, `top_neg_1_5`:untested, `top_neg_1_6`:untested, `top_neg_1p5`:untested, `top_neg_2`:untested, `top_neg_20`:untested, `top_neg_24`:untested, `top_neg_2_3`:untested, `top_neg_2_4`:untested, `top_neg_2_5`:untested, `top_neg_2p5`:untested, `top_neg_3`:untested, `top_neg_32`:untested, `top_neg_3_4`:untested, `top_neg_3_5`:untested, `top_neg_3p5`:untested, `top_neg_4`:untested, `top_neg_40`:untested, `top_neg_48`:untested, `top_neg_4_5`:untested, `top_neg_5`:untested, `top_neg_56`:untested, `top_neg_5_6`:untested, `top_neg_6`:untested, `top_neg_64`:untested, `top_neg_7`:untested, `top_neg_72`:untested, `top_neg_8`:untested, `top_neg_80`:untested, `top_neg_9`:untested, `top_neg_96`:untested, `top_neg_full`:untested, `top_neg_px`:untested, `top_px`:untested, `total`:untested, `touch_phase`:untested, `transition`:untested, `trigger`:same, `typography`:untested, `update`:untested, `v_flex`:untested, `visible`:untested, `w_0`:approximated, `w_0p5`:approximated, `w_1`:approximated, `w_10`:approximated, `w_11`:approximated, `w_112`:approximated, `w_12`:approximated, `w_128`:approximated, `w_16`:approximated, `w_1_12`:approximated, `w_1_2`:approximated, `w_1_3`:approximated, `w_1_4`:approximated, `w_1_5`:approximated, `w_1_6`:approximated, `w_1p5`:approximated, `w_2`:approximated, `w_20`:approximated, `w_24`:approximated, `w_2_3`:approximated, `w_2_4`:approximated, `w_2_5`:approximated, `w_2p5`:approximated, `w_3`:approximated, `w_32`:approximated, `w_3_4`:approximated, `w_3_5`:approximated, `w_3p5`:approximated, `w_4`:approximated, `w_40`:approximated, `w_48`:approximated, `w_4_5`:approximated, `w_5`:approximated, `w_56`:approximated, `w_5_6`:approximated, `w_6`:approximated, `w_64`:approximated, `w_7`:approximated, `w_72`:approximated, `w_8`:approximated, `w_80`:approximated, `w_9`:approximated, `w_96`:approximated, `w_auto`:approximated, `w_neg_0`:approximated, `w_neg_0p5`:approximated, `w_neg_1`:approximated, `w_neg_10`:approximated, `w_neg_11`:approximated, `w_neg_112`:approximated, `w_neg_12`:approximated, `w_neg_128`:approximated, `w_neg_16`:approximated, `w_neg_1_12`:approximated, `w_neg_1_2`:approximated, `w_neg_1_3`:approximated, `w_neg_1_4`:approximated, `w_neg_1_5`:approximated, `w_neg_1_6`:approximated, `w_neg_1p5`:approximated, `w_neg_2`:approximated, `w_neg_20`:approximated, `w_neg_24`:approximated, `w_neg_2_3`:approximated, `w_neg_2_4`:approximated, `w_neg_2_5`:approximated, `w_neg_2p5`:approximated, `w_neg_3`:approximated, `w_neg_32`:approximated, `w_neg_3_4`:approximated, `w_neg_3_5`:approximated, `w_neg_3p5`:approximated, `w_neg_4`:approximated, `w_neg_40`:approximated, `w_neg_48`:approximated, `w_neg_4_5`:approximated, `w_neg_5`:approximated, `w_neg_56`:approximated, `w_neg_5_6`:approximated, `w_neg_6`:approximated, `w_neg_64`:approximated, `w_neg_7`:approximated, `w_neg_72`:approximated, `w_neg_8`:approximated, `w_neg_80`:approximated, `w_neg_9`:approximated, `w_neg_96`:approximated, `w_neg_full`:approximated, `w_neg_px`:approximated, `w_px`:approximated, `weight`:untested, `whitespace_normal`:approximated, `width`:untested, `with_item_to_measure_index`:untested, `working_since`:untested, `write`:untested, `xs`:untested, `xxs`:untested, `year`:untested, `zoom_out`:untested, `zoom_window`:untested, `zoomable`:untested, `zoomed`:untested

## 優先缺口（使用次數 × 嚴重度）

| 分數 | 項目 | 分類 | shipped-mod 使用次數 |
|---|---|---|---|
| 420 | `.on_mouse_down()` | unsupported | 42 |
| 400 | `.relative()` | unsupported | 40 |
| 360 | `.tooltip()` | unsupported | 36 |
| 360 | `.absolute()` | unsupported | 36 |
| 332 | `.text_color()` | approximated | 332 |
| 231 | `.bg()` | approximated | 231 |
| 205 | `.flex_none()` | approximated | 205 |
| 179 | `.items_center()` | approximated | 179 |
| 178 | `.gap()` | approximated | 178 |
| 175 | `.text_size()` | approximated | 175 |
| 167 | `.notify()` | approximated | 167 |
| 167 | `.h()` | approximated | 167 |
| 150 | `.track_focus()` | unsupported | 15 |
| 150 | `.on_key_down()` | unsupported | 15 |
| 131 | `.rounded()` | approximated | 131 |
| 118 | `.size()` | approximated | 118 |
| 118 | `.px()` | approximated | 118 |
| 117 | `.close()` | untested | 39 |
| 100 | `.on_mouse_up()` | unsupported | 10 |
| 99 | `.flex_1()` | approximated | 99 |
| 93 | `.w()` | approximated | 93 |
| 84 | `.hover()` | approximated | 84 |
| 80 | `.on_size_change()` | unsupported | 8 |
| 72 | `.top()` | untested | 24 |
| 72 | `.focus()` | untested | 24 |
| 66 | `.button()` | untested | 22 |
| 66 | `.border_color()` | approximated | 66 |
| 63 | `.on()` | untested | 21 |
| 63 | `.left()` | untested | 21 |
| 61 | `.stop_propagation()` | approximated | 61 |

## Baseline pin 與 universal verdict（refs #692）

`compat/baseline.json` 記錄量測到的 pin：upstream `herdrdev/herdr-app` @ `3b155aa71d89`（280 exports、3733 members、24 shipped mods）、vendored herdr-shell pin `3178841720b1`、typings snapshot 與 corpus index 的 sha256。原始 `.d.ts` 與 shipped-mod corpus 原始碼未 vendor（僅 names/kinds 快照），baseline 內列為 absent。

Per-surface verdict 由 hand-reviewed 分類以明示規則推導：app = upstream 本身（full；GUI UNVERIFIED）、rtui = same→full / approximated / unsupported→denied（throw/reject）或 missing / untested、universal = denied/missing 沿用、其餘 untested，直到 slice 2/3 有 per-export trace 證據。Universal 是 verify 算出的 verdict，不是作者宣告，也不是 #673 的 mod badge。

| surface | exports (280) | methods (3570) |
|---|---|---|
| app | full 280 / approximated 0 / denied 0 / missing 0 / untested 0 | full 3570 / approximated 0 / denied 0 / missing 0 / untested 0 |
| rtui | full 4 / approximated 86 / denied 17 / missing 56 / untested 117 | full 11 / approximated 1458 / denied 0 / missing 157 / untested 1944 |
| universal | full 0 / approximated 0 / denied 17 / missing 56 / untested 207 | full 0 / approximated 0 / denied 0 / missing 157 / untested 3413 |

rtui-only（just-us）host API：38 個 loader binding 無 upstream 對應，逐一登記在 registry `rtui_only`；新增 binding 未登記、或 convert-mod 表出現 registry 外名稱，CI gate 失敗。

Manifest parser：rtui `mod.json` 忽略未知欄位（`config.rs` apply_manifest，含 universal metadata 的測試）；upstream app `mod.json` parser 不在此 tree，UNVERIFIED；vendored `gpui-shell.json` parser 拒絕未知欄位（不同 manifest）。結論：sidecar-safe — universal metadata 在 upstream 行為驗證前不得要求放進 `mod.json`。

## Declarative vocabulary v1（refs #692 slice 2）

`compat/vocabulary.json` 是宣告式 UI 詞彙合約：mod 可產生的 UiNode kind、headless 攤平成的 panel wire row、caps、id 規則、verb/event 與 fallback 規則。新增 kind 未登記（或 caps 與 `headless.rs` 不符）CI gate 失敗。分類：full = 攜帶欄位全 honoured、approximated = 可用但有列明的 dropped 欄位/fallback、unsupported = 誠實 unsupported row 且 universal verdict 上限 Partial、untested = 未驗證。

Caps：rows 200、text 500 chars、input 4096 chars、group depth 4、image 262144 bytes、id ≤128 chars（ASCII alnum + `_-. :`）。

| node | wire | rtui | webview | universal | fallback |
|---|---|---|---|---|---|
| `button` | `button|text` | full | approximated | approximated | missing/invalid on_click id -> dim text row, action lost |
| `canvas` | `canvas|unsupported` | full | approximated | approximated | over cap or no drawable shape -> unsupported row naming counts; open in TUI dock |
| `div` | `group|flatten` | full | approximated | approximated | root/deep div flattens; title kept as bold text |
| `flowchart` | `flowchart` | full | approximated | approximated | declarative flowchart row; frontend that cannot paint shows text summary (approximated, not Partial cap) |
| `h_flex` | `group|flatten` | full | approximated | approximated | root/deep h_flex flattens and row layout is lost |
| `image` | `image|unsupported` | full | approximated | approximated | missing/refused/over-cap/unknown-format asset -> unsupported row naming why |
| `input` | `input|unsupported` | full | approximated | approximated | missing/invalid input_id -> unsupported row |
| `list` | `text` | full | approximated | approximated | one text row per item; approximated, no list semantics on wire |
| `paragraph` | `text` | full | approximated | approximated | node without text emits no row |
| `pty_pane` | `pty` | full | approximated | approximated | no terminal/no output -> pty row with honest note, never demo; open terminal to type |
| `svg` | `image|unsupported` | full | approximated | approximated | missing/refused/over-cap/non-utf8 asset -> unsupported row naming why |
| `table` | `text` | full | approximated | approximated | one joined text row per table row; approximated, no table semantics on wire |
| `text` | `text` | full | approximated | approximated | node without text emits no row |
| `textarea` | `input|unsupported` | full | approximated | approximated | missing/invalid input_id -> unsupported row |
| `v_flex` | `group|flatten` | full | approximated | approximated | plain/root/deep v_flex flattens; titled nested v_flex groups as column |

| wire row | fields |
|---|---|
| `button` | kind, id, label, active, disabled |
| `canvas` | kind, title, view_w, view_h, shapes, bg?, dropped? |
| `flowchart` | kind, text, nodes, edges |
| `group` | kind, label, layout (row\|column), rows |
| `image` | kind, alt, src (data URI only) |
| `input` | kind, id, value, placeholder, multiline, rows |
| `pty` | kind, terminal, title, lines, truncated_lines, scroll, note |
| `text` | kind, text, bold?, dim? |
| `unsupported` | kind, node, text, note |

Verb：`mod` open / panel / panel-action（`button` id）/ panel-input（`input` id + `value`）；event：`panel.changed`、`snapshot.invalidated`、`notify`。未知 kind/id 一律 explicit error 或 unsupported row，絕不 silent no-op。`panel.html` escape hatch 的 host/SDK 已實作，backend auto-serving 已接上（refs #770）；它必須有本詞彙的 declarative fallback，否則誠實標 Partial/webview-only；它本身不升級 verdict。

UNVERIFIED：upstream mod.json parser strictness、真實 browser / VS Code GUI 渲染、Android WebView、herdr-app GUI panel.html、live multi-client session、run/exec partial policy、live hc、gesture/action/input 路徑、upstream shipped corpus、canvas live frame（load 下）、live pty input/stream（僅 read-only snapshot）。

## Trace harness 與 universal verdict（refs #692 slice 3）

`scripts/mod-compat.py trace --bin <herdr-rtui>` 以 isolated headless instance（無 live hc、live:false）逐一 panel-open shipped corpus，記錄 wire rows、unsupported nodes、ignored_effects 與 error；static scan 記錄 herdr.* API 與 builder node kinds。Verdict 由 trace + registry + vocabulary 以明示規則計算（Full > Compatible > Partial > Unsupported；approximated/untested 上限 Compatible；unknown/unsupported API、rtui-only API 在非 rtui surface、unsupported node 上限 Partial；panel error 在 webview/universal 為 Unsupported、rtui 為 Partial）。範圍僅 panel-open render：button/input gesture 路徑未 exercised，gesture-bound effects 只記錄不觸發。`compat/trace-baseline.json` 為 committed baseline；corpus source、verdict 或 dynamic trace 漂移 gate 失敗。

Static verdict（refs #772）：binary 內建同一套 static scan + 規則（registry/vocabulary 由本 script generate 成 Rust tables，drift gate 失敗），不執行 mod code，labelled static、上限 Compatible、永遠不是 Full，reasons 逐項命名；panel.html 無 declarative fallback 時 webview/universal 上限 Partial（webview-only）；manifest 壞掉或 entry 缺失 = 無 verdict + error 命名。顯示位置：TUI picker 的 `uni:Compatible`/`uni:Partial`/`uni:—`、`--list-mods`、`--install-mod` review（validation 執行 candidate 之前）、`--check`（resolved mod + reasons）、headless `mods[]` 的 `verdict {rtui,webview,universal,scope:"static",reasons}`、VS Code Mods tree description/tooltip。Project mod 在 trust 之前也以 static read 計算，trust 仍排前面且 gate 執行。Corpus gate：shipped mods 的 static verdict 對照本 baseline，差異只准 named dynamic reasons（trace Full vs static cap、panel error、no wire rows、unsupported wire nodes）。

| mod | rtui | webview | universal | wire rows | unsupported | error |
|---|---|---|---|---|---|---|
| braille-clock | Full | Compatible | Compatible | group, text |  |  |
| causal-graph | Compatible | Partial | Partial | button, group, text |  |  |
| changelog | Compatible | Partial | Partial | button, group, text |  |  |
| deskdive | Compatible | Partial | Partial | button, group, text |  |  |
| example | Compatible | Partial | Partial | button, group, text |  |  |
| example-agents | Compatible | Partial | Partial | button, group, text |  |  |
| example-async | Compatible | Partial | Partial | button, group, text |  |  |
| example-badge | Compatible | Partial | Partial | button, text |  |  |
| example-button | Compatible | Compatible | Compatible | button, group, text |  |  |
| example-canvas | Full | Compatible | Compatible | button, canvas, group, text |  |  |
| example-child | Full | Partial | Partial | button, group, text |  |  |
| example-compat | Compatible | Partial | Partial | button, group, text |  |  |
| example-counter | Compatible | Compatible | Compatible | button, group, text |  |  |
| example-flowchart | Compatible | Partial | Partial | button, group, text |  |  |
| example-help | Full | Partial | Partial | group, text |  |  |
| example-imports | Compatible | Partial | Partial | button, text |  |  |
| example-input | Compatible | Compatible | Compatible | button, group, input, text |  |  |
| example-json | Full | Compatible | Compatible | text |  |  |
| example-layout | Compatible | Compatible | Compatible | button, group, text |  |  |
| example-monitor | Compatible | Partial | Partial | button, group, pty, text |  |  |
| example-paint | Full | Compatible | Compatible | button, canvas, group, text |  |  |
| example-panel | Compatible | Partial | Partial | button, group, image, input, text |  |  |
| example-plan | Compatible | Partial | Partial | button, text |  |  |
| example-progress | Compatible | Compatible | Compatible | button, group, text |  |  |
| example-stdlib | Partial | Partial | Partial | text |  |  |
| example-theme | Compatible | Partial | Partial | group, text |  |  |
| example-toggle | Compatible | Compatible | Compatible | button, group, text |  |  |
| files-diff | Compatible | Partial | Partial | button, group, text |  |  |
| gameboy | Compatible | Compatible | Compatible | button, canvas, group, text |  |  |
| gitea | Compatible | Partial | Partial | button, text |  |  |
| herdr | Compatible | Partial | Partial | button, group, text |  |  |
| herdr-cm | Partial | Partial | Partial | button, group, text |  |  |
| layout-1998 | Compatible | Partial | Partial | button, group, pty, text |  |  |
| layout-board | Compatible | Partial | Partial | button, group, text |  |  |
| layout-code | Compatible | Partial | Partial | button, group, pty, text |  |  |
| layout-herdr | Partial | Partial | Partial | button, group, pty, text |  |  |
| layout-pasture | Compatible | Partial | Partial | button, group, text |  |  |
| layout-report-issue | Compatible | Partial | Partial | button, group, text |  |  |
| layout-terminals | Compatible | Partial | Partial | button, group, pty, text |  |  |
| legacy-hotkeys | Compatible | Partial | Partial | group, text |  |  |
| paint-clock | Full | Compatible | Compatible | button, canvas, group, text |  |  |
| report-issue | Compatible | Partial | Partial | button, group, text |  |  |

UNVERIFIED：live hc、GUI/WebView 實際渲染、gesture/action/input 路徑、upstream shipped corpus（不在 tree）。

## Universal manifest / types / capabilities（slice 4）

Sidecar `herdr.universal.json`（schema `compat/manifest-schema.json`）宣告 renderers/ui/panel；sidecar 優先於 mod.json additive `universal` 物件（rtui 忽略 unknown fields，upstream parser UNVERIFIED，所以 portable 形式是 sidecar）。Verdict 由 verify 計算，作者宣告 verdict/badge 會被 gate 拒絕。`panel.html` 必須有 declarative fallback 或誠實 Partial/webview-only label。

`compat/herdr.d.ts` 由 registry 生成（280 exports 標註 @compat class，rtui-only 標 just-us），drift 時 check 失敗。`herdr.capabilities()` 回傳 surface=rtui、vocabulary v1、15 node kinds、9 wire rows、exports {'same': 4, 'approximated': 86, 'unsupported': 73, 'untested': 117}、rtuiOnly 38。convert-mod 輸出附 sidecar + computed verdict note。

`run`/`exec` 為 approximated、不是 denied：`run` 對應 37/82 upstream commands（其餘 honest toast），`exec` 為 真實 argv 執行（demo/snapshot/check 拒絕）；partial policy 仍列 UNVERIFIED。

## herdr.run 指令（refs #424）

Upstream 語意：已知指令的參數驗證同步 throw；dispatch 非同步，失敗以 status/toast 呈現，絕不假裝成功。`commands()` 列出支援子集。`refresh` 是 herdr-rtui 擴充。

| 分類 | 指令 |
|---|---|
| same | `layout.switch`、`app.help`、`window.close` |
| approximated | `space.new`（spawn 新 space instance，labels rtui.space.id/name）、`tab.new`、`tab.close`/`pane.close`（只關 view，terminal 繼續跑）、`tab.rename`（local）、`tab.move`、`pane.split`、`terminal.open`、`terminal.pin`（local pin）、`terminal.kill`、`space.select/next/prev`、`tab.select/next/prev`、`pane.zoom`、`pane.focus`、`pane.go`、`terminal.peek`（focus）、`agent.focus/next/prev/select`、`layout.toggle/show/hide/resize`（僅 sidebar）、`mod.open`（只開）、`overlay.close`、`app.feedback`、`app.palette`（menu）、`app.theme`（preset 或 themes/<name>.json）、`app.quit` |
| unsupported（誠實 toast） | `app.settings`、`layout.select/set/clone/reset`、`space.move/close/rename`、`pane.rename/resize/swap`、`tab.settle/unsettle`、`window.minimize/maximize`、`app.welcome/whats_new/check_updates/download_update/test_notification/update_core/reset/zoom_in/zoom_out/zoom_reset/update/restart/hide/hide_others/show_all`、`terminal.keep/park/right_click/show/select_all/select/adjust_selection/clear_selection/copy/scroll/send_key/paste/paste_image/search`、`mod.clone`、`<mod>.<command>`、未知名稱 |

## herdr-rtui 擴充（upstream 無對應）

| 項目 | 分類 | 說明 |
|---|---|---|
| `xWindowCapture({windowId})` / `xWindowStop()` | rtui-only | gesture-bound，經 Rio 把 X11 視窗顯示在選取 pane 上（refs #468）；timer/render/load 會 throw；非 Rio 外層 terminal 誠實顯示 status，不假裝 |
| `bundle(action, params, {timeoutMs})` | rtui-only | typed native bundle 自我升級原語（refs #537）：fetch（僅 https、http 僅 loopback、size cap、sha256、cache）、sha256、extract tar.gz path-jail、read/write/stat/list/mkdir/copy/rename/remove、flip/swap/chmod；所有路徑 jail 在 params.root、未知 action/param 拒絕、demo/check/snapshot 拒絕。Upstream 無對應——使用它的 mod 無法未修改直接在 upstream 跑（compat cost） |
| `--run-mod <path> -- <args>` / `globalThis.herdrCliMain(args)` | rtui-only | headless QuickJS CLI entry（refs #537）：無 TTY/hc/demo，bundle+exec live，hc/worktree/llmComplete 以 headless 名義拒絕，{code,output} exit code。Upstream 無對應 |
| `image({svg, alt, w, h})` inline SVG | rtui-only | dynamic inline SVG string panel（refs #567）：64 KiB cap、panel cap 96x32 cells、allocated-rect kitty upload、alt fallback、external/data: refs 拒絕。Upstream `image()` 只有 asset-path——使用 object form 的 mod 無法未修改直接在 upstream 跑（compat cost） |
| `image({regions})` / `image(path, {regions})` / `.regions([...])` click regions | rtui-only | normalized 0..1 rects over the picture content，dispatch action 如 button（refs #573）：host 經 inline-SVG letterbox mapping（resize-safe），overlap 以最後一個 region 為準，hover/pressed 在 raster 描邊 + #571 cell paint，active 由 mod 標記。Upstream `image()` 無 region hit-test——使用 regions 的 mod 無法未修改直接在 upstream 跑（compat cost） |
| `button(label, action, {active: true})` | rtui-only | mod 標記的 toggle/panel button 狀態，靜止時 accent highlight（refs #571）；host hover/pressed feedback 對每個可點 button 自動生效。Upstream toggle 狀態是 `.selected(bool)`（這裡也支援）——options-object 形式無法未修改直接在 upstream 跑（compat cost） |
| `action("key:j")` 等 | rtui-only | mod pane focus 且無 Input focus 時，plain j/k/方向鍵/Enter/Esc dispatch 到 `key:j`/`key:k`/`key:up`/`key:down`/`key:enter`/`key:esc` handler（refs #468） |


## Golden shipped mods（未修改直接在 rtui 跑）

以 `scripts/mod-compat.py golden --upstream <herdr-app checkout> --bin <herdr-rtui> [--hc <herdr-core>]` 執行。Check/snapshot 用 demo 資料；real-hc 欄為有記錄時的 live PTY 執行。herdr-app GUI 未註明即為 UNVERIFIED。

Binary: `herdr-rtui 0.2.10`; upstream @ `3b155aa71d89`; real hc: isolated session, 24 mods, 3s PTY each.

| mod | --check | --snapshot | real hc |
|---|---|---|---|
| agents | rc0 | rc0 | alive+live |
| changes | rc0 | rc0 | alive+live |
| confirm | rc0 | rc0 | alive+live |
| files | rc0 | rc0 | alive+live |
| help | rc0 | rc0 | alive+live |
| machine-add | rc0 | rc0 | alive+live |
| menu | rc0 | rc0 | alive+live |
| new-menu | rc0 | rc0 | alive+live |
| pane | rc0 | rc0 | alive+live |
| peek | rc0 | rc0 | alive+live |
| picker | rc0 | rc0 | alive+live |
| prompt | rc0 | rc0 | alive+live |
| sheet-pane | rc0 | rc0 | alive+live |
| sheet-side | rc0 | rc0 | alive+live |
| sheet-tabs | rc0 | rc0 | alive+live |
| spaces | rc0 | rc0 | alive+live |
| tabs | rc0 | rc0 | alive+live |
| terminals-bar | rc0 | rc0 | alive+live |
| terminals-pane | rc0 | rc0 | alive+live |
| toast | rc0 | rc0 | alive+live |
| win98 | rc0 | rc0 | alive+live |
| workspace-chrome | rc0 | rc0 | alive+live |
| workspace-status | rc0 | rc0 | alive+live |
| worktree | rc0 | rc0 | alive+live |

