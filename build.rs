use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use std::process::Command;

fn main() {
    let qt_version = Command::new("pkg-config")
        .args(["--modversion", "Qt6Core"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .or_else(|| {
            Command::new("qmake6")
                .args(["-query", "QT_VERSION"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=QT_VERSION={}", qt_version);

    CxxQtBuilder::new_qml_module(
        QmlModule::new("ZestBay")
            .qml_file("qml/main.qml")
            .qml_file("qml/GraphView.qml")
            .qml_file("qml/GraphMenus.qml")
            .qml_file("qml/GraphTools.qml")
            .qml_file("qml/GraphMeters.qml")
            .qml_file("qml/GraphMixer.qml")
            .qml_file("qml/PluginBrowser.qml")
            .qml_file("qml/PluginParams.qml")
            .qml_file("qml/RuleEditor.qml")
            .qml_file("qml/PluginManager.qml")
            .qml_file("qml/MidiMappings.qml")
            .qml_file("qml/Preferences.qml")
            .qml_file("qml/CpuOverlay.qml")
            .qml_file("qml/About.qml")
            .qml_file("qml/ShortcutsDialog.qml")
            .qml_file("qml/SubgraphDialog.qml")
            .qml_file("qml/VirtualDeviceDialog.qml")
            .qml_file("qml/ZbBadge.qml")
            .qml_file("qml/ZbButton.qml")
            .qml_file("qml/ZbCard.qml")
            .qml_file("qml/ZbCountPill.qml")
            .qml_file("qml/ZbDialogHeader.qml")
            .qml_file("qml/ZbDialog.qml")
            .qml_file("qml/ZbDivider.qml")
            .qml_file("qml/ZbIcon.qml")
            .qml_file("qml/ZbLogo.qml")
            .qml_file("qml/ZbMenu.qml")
            .qml_file("qml/ZbMenuItem.qml")
            .qml_file("qml/ZbMenuSeparator.qml")
            .qml_file("qml/ZbSearchField.qml")
            .qml_file("qml/ZbSectionLabel.qml")
            .qml_file("qml/ZbSegmented.qml")
            .qml_file("qml/ZbScrollBar.qml")
            .qml_file("qml/ZbSlider.qml")
            .qml_file("qml/ZbSwitch.qml")
            .qml_file("qml/ZbTextField.qml")
            .qml_file("qml/ZbTooltip.qml")
            .qml_file("qml/ZbValueField.qml")
            .qml_file("qml/ZbWheelScroll.qml")
            .qml_file("qml/ZbWindow.qml")
            .qml_file(QmlFile::from("qml/Theme.qml").singleton(true))
            .qml_file(QmlFile::from("qml/Glyphs.qml").singleton(true)),
    )
    .qrc_resources(["qml/qmldir"])
    .qrc_resources([
        "qml/graph/Data.js",
        "qml/graph/Drawing.js",
        "qml/graph/History.js",
        "qml/graph/HitTesting.js",
        "qml/graph/Input.js",
        "qml/graph/Meters.js",
        "qml/graph/Nodes.js",
        "qml/graph/Paint.js",
        "qml/graph/Placement.js",
        "qml/graph/Selection.js",
        "qml/graph/Subgraphs.js",
        "qml/graph/Viewport.js",
        "qml/graph/Wires.js",
    ])
    .qrc_resources([
        "fonts/IBMPlexMono-Medium.ttf",
        "fonts/IBMPlexMono-Regular.ttf",
        "fonts/IBMPlexSans-Medium.ttf",
        "fonts/IBMPlexSans-Regular.ttf",
        "fonts/IBMPlexSans-SemiBold.ttf",
    ])
    .qt_module("Network")
    .files(["src/ui/qobject_bridge.rs"])
    .build();
}
