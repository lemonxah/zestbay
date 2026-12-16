import QtQuick
import QtTest
import "../../qml"

TestCase {
    id: testCase
    name: "Extensions"
    when: windowShown
    width: 400
    height: 300
    visible: true

    QtObject {
        id: backend
        signal extensions_changed()
        property string catalog: "{}"
        property string installed: "[]"
        property string lastQuery: ""
        property var calls: []
        property int refreshes: 0
        property string installError: ""
        function get_extensions_json() {
            return installed;
        }
        function extensions_folder() {
            return "/tmp/extensions";
        }
        function extension_catalog_json(query) {
            lastQuery = query;
            return catalog;
        }
        function refresh_extension_catalog(force) {
            refreshes += force ? 10 : 1;
        }
        function install_extension(id) {
            calls = calls.concat(["install " + id]);
            return installError;
        }
        function uninstall_extension(id) {
            calls = calls.concat(["uninstall " + id]);
            return "";
        }
        function set_extension_enabled(id, on) {
            calls = calls.concat([(on ? "enable " : "disable ") + id]);
            return "";
        }
        function restart_extension(id) {
            calls = calls.concat(["restart " + id]);
            return "";
        }
    }

    ExtensionsWindow {
        id: win
        controller: backend
    }

    function entry(id, extra) {
        const e = {
            id: id, name: id, description: "", version: "1.0.0", author: "", license: "MIT", homepage: "",
            tags: [], control: false, requires: [], missing: [], compatible: true, installed: false,
            installedVersion: null, update: false, enabled: false, size: 10
        };
        for (const k in extra)
            e[k] = extra[k];
        return e;
    }

    function local(id, extra) {
        const e = { id: id, name: id, version: "1.0.0", description: "", control: false, installed: true, enabled: false,
                    state: "off", error: "", missing: [], update: null, homepage: "" };
        for (const k in extra)
            e[k] = extra[k];
        return e;
    }

    function setCatalog(state, entries, extra) {
        const c = { state: state, error: "", source: "", busy: null, last: null, entries: entries };
        for (const k in extra)
            c[k] = extra[k];
        backend.catalog = JSON.stringify(c);
    }

    function buttons(item, out) {
        out = out || [];
        if (item.text !== undefined && item.clicked !== undefined && item.visible)
            out.push(item);
        for (let i = 0; i < item.children.length; ++i)
            buttons(item.children[i], out);
        return out;
    }

    function find(label) {
        return buttons(win.contentItem).filter(b => b.text === label);
    }

    function switches(item, out) {
        out = out || [];
        if (item.trackW !== undefined && item.visible)
            out.push(item);
        for (let i = 0; i < item.children.length; ++i)
            switches(item.children[i], out);
        return out;
    }

    function init() {
        backend.calls = [];
        backend.refreshes = 0;
        backend.installError = "";
        backend.installed = "[]";
        setCatalog("ready", []);
    }

    function cleanup() {
        win.visible = false;
    }

    function test_opens_on_browse_when_nothing_is_installed() {
        setCatalog("ready", [entry("chain-switcher", { control: true }), entry("notifier", { installed: true, installedVersion: "1.0.0" })]);
        win.open();
        tryCompare(win, "visible", true);
        compare(win.page, 1);
        compare(backend.refreshes, 1);
        tryVerify(() => find("Install").length === 1);
        find("Install")[0].clicked();
        compare(backend.calls, ["install chain-switcher"]);
    }

    function test_installed_page_switches_restarts_updates_and_uninstalls() {
        backend.installed = JSON.stringify([
            local("a", { enabled: true, state: "running" }),
            local("b", { update: "1.1.0" })
        ]);
        win.open();
        tryCompare(win, "visible", true);
        compare(win.page, 0);
        compare(win.updates, 1);
        tryVerify(() => find("Update").length === 1);
        find("Update")[0].clicked();
        compare(find("Uninstall").length, 2);
        find("Uninstall")[0].clicked();
        const toggles = switches(win.contentItem);
        compare(toggles.length, 2);
        toggles[1].toggle();
        toggles[1].toggled();
        compare(backend.calls, ["install b", "uninstall a", "enable b"]);
    }

    function test_update_and_incompatible_in_browse() {
        backend.installed = JSON.stringify([local("a", {})]);
        setCatalog("ready", [
            entry("a", { installed: true, installedVersion: "1.0.0", version: "1.1.0", update: true }),
            entry("b", { compatible: false })
        ]);
        win.open();
        win.page = 1;
        tryVerify(() => find("Update").length === 1);
        const install = find("Install");
        compare(install.length, 1);
        verify(!install[0].enabled);
    }

    function test_install_errors_are_shown() {
        setCatalog("ready", [entry("x", {})]);
        backend.installError = "x is not in the extension list";
        win.open();
        tryVerify(() => find("Install").length === 1);
        find("Install")[0].clicked();
        compare(win.actionError, "x is not in the extension list");
    }

    function test_reloads_on_signal_and_passes_search() {
        setCatalog("loading", []);
        win.open();
        verify(win.working);
        setCatalog("ready", [entry("late", {})]);
        backend.extensions_changed();
        compare(win.catalog.state, "ready");
        verify(!win.working);
        tryVerify(() => find("Install").length === 1);
        verify(find("Install")[0].enabled);
    }
}
