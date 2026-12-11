.pragma library

var MODIFIERS = [Qt.Key_Control, Qt.Key_Shift, Qt.Key_Alt, Qt.Key_AltGr, Qt.Key_Meta,
                 Qt.Key_Super_L, Qt.Key_Super_R, Qt.Key_Hyper_L, Qt.Key_Hyper_R,
                 Qt.Key_CapsLock, Qt.Key_NumLock]

var NAMES = {}
NAMES[Qt.Key_Space] = "space"
NAMES[Qt.Key_Tab] = "Tab"
NAMES[Qt.Key_Backtab] = "Tab"
NAMES[Qt.Key_Return] = "Return"
NAMES[Qt.Key_Backspace] = "BackSpace"
NAMES[Qt.Key_Insert] = "Insert"
NAMES[Qt.Key_Delete] = "Delete"
NAMES[Qt.Key_Home] = "Home"
NAMES[Qt.Key_End] = "End"
NAMES[Qt.Key_PageUp] = "Page_Up"
NAMES[Qt.Key_PageDown] = "Page_Down"
NAMES[Qt.Key_Left] = "Left"
NAMES[Qt.Key_Right] = "Right"
NAMES[Qt.Key_Up] = "Up"
NAMES[Qt.Key_Down] = "Down"
NAMES[Qt.Key_Pause] = "Pause"
NAMES[Qt.Key_Print] = "Print"
NAMES[Qt.Key_ScrollLock] = "Scroll_Lock"
NAMES[Qt.Key_Menu] = "Menu"
NAMES[Qt.Key_Minus] = "minus"
NAMES[Qt.Key_Equal] = "equal"
NAMES[Qt.Key_BracketLeft] = "bracketleft"
NAMES[Qt.Key_BracketRight] = "bracketright"
NAMES[Qt.Key_Backslash] = "backslash"
NAMES[Qt.Key_Semicolon] = "semicolon"
NAMES[Qt.Key_Apostrophe] = "apostrophe"
NAMES[Qt.Key_QuoteLeft] = "grave"
NAMES[Qt.Key_Comma] = "comma"
NAMES[Qt.Key_Period] = "period"
NAMES[Qt.Key_Slash] = "slash"
NAMES[Qt.Key_VolumeUp] = "XF86AudioRaiseVolume"
NAMES[Qt.Key_VolumeDown] = "XF86AudioLowerVolume"
NAMES[Qt.Key_VolumeMute] = "XF86AudioMute"
NAMES[Qt.Key_MicMute] = "XF86AudioMicMute"
NAMES[Qt.Key_MediaPlay] = "XF86AudioPlay"
NAMES[Qt.Key_MediaTogglePlayPause] = "XF86AudioPlay"
NAMES[Qt.Key_MediaStop] = "XF86AudioStop"
NAMES[Qt.Key_MediaNext] = "XF86AudioNext"
NAMES[Qt.Key_MediaPrevious] = "XF86AudioPrev"

var KEYPAD = {}
KEYPAD[Qt.Key_Plus] = "KP_Add"
KEYPAD[Qt.Key_Minus] = "KP_Subtract"
KEYPAD[Qt.Key_Asterisk] = "KP_Multiply"
KEYPAD[Qt.Key_Slash] = "KP_Divide"
KEYPAD[Qt.Key_Enter] = "KP_Enter"
KEYPAD[Qt.Key_Period] = "KP_Decimal"
KEYPAD[Qt.Key_Comma] = "KP_Decimal"

function isModifier(key) {
    return MODIFIERS.indexOf(key) >= 0
}

function keyName(key, modifiers) {
    var digit = key >= Qt.Key_0 && key <= Qt.Key_9
    if (modifiers & Qt.KeypadModifier) {
        if (digit) return "KP_" + (key - Qt.Key_0)
        if (KEYPAD[key]) return KEYPAD[key]
    }
    if (digit) return String(key - Qt.Key_0)
    if (key >= Qt.Key_A && key <= Qt.Key_Z) return String.fromCharCode(key).toLowerCase()
    if (key >= Qt.Key_F1 && key <= Qt.Key_F35) return "F" + (key - Qt.Key_F1 + 1)
    return NAMES[key] || ""
}

function fromKey(key, modifiers) {
    var name = keyName(key, modifiers)
    if (name === "") return ""
    var parts = []
    if (modifiers & Qt.ControlModifier) parts.push("CTRL")
    if (modifiers & Qt.AltModifier) parts.push("ALT")
    if (modifiers & Qt.ShiftModifier) parts.push("SHIFT")
    if (modifiers & Qt.MetaModifier) parts.push("LOGO")
    parts.push(name)
    return parts.join("+")
}

function label(trigger) {
    return trigger.split("+").map(function(part) {
        if (part === "LOGO") return "Super"
        if (part === "CTRL" || part === "ALT" || part === "SHIFT")
            return part.charAt(0) + part.slice(1).toLowerCase()
        return part.length === 1 ? part.toUpperCase() : part.replace(/^XF86/, "").replace(/_/g, " ")
    }).join("+")
}

function hyprlandBind(trigger, id) {
    var parts = trigger.split("+")
    var key = parts.pop()
    var mods = parts.map(function(m) { return m === "LOGO" ? "SUPER" : m }).join(" ")
    return "bind = " + mods + ", " + key + ", global, zestbay:" + id
}
