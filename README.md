# ZestBay

<p align="center">
  <img src="images/logo/zestbay-logo.svg" alt="ZestBay" width="420">
</p>

<p align="center">
  <strong>A PipeWire patchbay and audio routing manager with integrated LV2, LADSPA, VST2, VST3, and CLAP plugin hosting.</strong>
</p>

<p align="center">
  Built with Rust + Qt6/QML for a fast, native Linux desktop experience.
</p>

<p align="center">
  <a href="https://zestworx.com/zestbay"><strong>Website</strong></a>
  &middot; <a href="#installation">Install</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/releases/latest">Releases</a>
</p>

<p align="center">
  <a href="https://github.com/lemonxah/zestbay/actions"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fbuild.json" alt="Build of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/actions/workflows/check.yml"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ftests.json" alt="Tests of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fartifacts.json" alt="Files attached to the latest release"></a>
</p>

<table align="center">
  <tr><th>Where</th><th>Version</th></tr>
  <tr><td><a href="https://github.com/lemonxah/zestbay/releases/latest">Latest release</a> <sub>AppImage, Fedora RPM, Debian 12/13 .deb</sub></td><td><a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Frelease.json" alt="Latest release version"></a></td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 24.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-24.04.json" alt="Ubuntu 24.04 version"></a></td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 26.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-26.04.json" alt="Ubuntu 26.04 version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">Arch Linux</a> <sub>extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Farch.json" alt="Arch Linux version"></a></td></tr>
  <tr><td><a href="https://packages.cachyos.org/package/cachyos-extra-v3/x86_64_v3/zestbay">CachyOS</a> <sub>cachyos-extra</sub></td><td><a href="https://packages.cachyos.org/package/cachyos-extra-v3/x86_64_v3/zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fcachyos.json" alt="CachyOS version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">EndeavourOS</a> <sub>Arch extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fendeavouros.json" alt="EndeavourOS version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>stable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-stable.json" alt="Manjaro stable version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>unstable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-unstable.json" alt="Manjaro unstable version"></a></td></tr>
  <tr><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/">Fedora</a> <sub>Audinux COPR</sub></td><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ffedora-audinux.json" alt="Fedora version"></a></td></tr>
</table>

<p align="center"><sub>Green is the latest release, red is behind it. Distro packages are kept up to date by their packagers.</sub></p>

---

## What is ZestBay?

ZestBay is a visual audio routing tool for PipeWire on Linux. It lets you see every audio node in your system (applications, hardware devices, virtual sinks), connect and disconnect ports with drag-and-drop, host LV2, LADSPA, VST2, VST3, and CLAP effects plugins inline, watch levels with built-in meters on any node or port, define patchbay rules that automatically restore your routing (or keep things apart) whenever devices or apps appear, group plugin chains into reusable subgraphs, and create virtual devices. Pick how wires are drawn, choose from five built-in colour palettes, or theme the whole app with your own CSS that reloads as you edit it.

## Screenshots

<p align="center">
  <img src="docs/screenshots/main-dark.png" alt="ZestBay patchbay (dark theme)" width="100%">
</p>

<table>
  <tr>
    <td><img src="docs/screenshots/rules.png" alt="Auto-connect rules"></td>
    <td><img src="docs/screenshots/add-plugin.png" alt="Add plugin"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/parameters.png" alt="Plugin parameters with MIDI learn"></td>
    <td><img src="docs/screenshots/cpu-usage.png" alt="CPU usage"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/presets.png" alt="Preset dropdown on a plugin node" width="320"></td>
    <td valign="top"><strong>Plugin presets</strong><br>Every plugin node has a preset dropdown and a Save button. Save a plugin's settings once, then pick them on any other instance, or make one the default so new instances start from it. See <a href="#plugin-presets">Plugin Presets</a>.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/meters-crop.png" alt="Level meters: a meter card, and meters snapped onto Daw Sink's inputs and the Microphone's output"></td>
    <td valign="top"><strong>Level meters</strong><br>Add a meter from the canvas menu and see each channel's level right in the graph, or snap it onto the port it meters so the bars sit under that port's name (here under Daw Sink's inputs and the Microphone's output). Right-click a node → <em>Meter inputs</em> or <em>Meter outputs</em> meters all its ports at once. See <a href="#level-meters">Level Meters</a>.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/meter-menu-crop.png" alt="Canvas menu with the Add meter submenu" width="360"></td>
    <td><img src="docs/screenshots/node-meters-crop.png" alt="A node's menu with Unsnap meter, Remove snapped meter, Meter inputs and Meter outputs"></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/main-light.png" alt="ZestBay patchbay (light theme)" width="100%">
</p>

<sub>Screenshots show the application UI with sample data.</sub>

## How it differs from other tools

### vs. qpwgraph

qpwgraph is a straightforward PipeWire graph editor. ZestBay goes further:

- **LV2, LADSPA, VST2, VST3, and CLAP plugin hosting** -- Insert effects (EQ, compressor, reverb, etc.) directly into the PipeWire graph without needing a DAW or separate plugin host. ZestBay creates real PipeWire filter nodes with RT-safe DSP processing. Comprehensive LV2 extension support (URID, worker, state, log, options, buf-size, data-access, instance-access) means most LV2 plugins load without issues. VST2, VST3, and CLAP plugins are hosted with parameter, state, and native UI support. LADSPA plugins are hosted with parameters and bypass (the format has no UI or state API); when the LV2 build of the same plugin is installed and has a UI, Add plugin marks the LADSPA entry "UI in LV2 version".
- **Native plugin UIs** -- Open the original plugin interfaces. LV2 UIs (GTK3 and X11) are hosted directly, with no suil, plus KXStudio external UIs (the plugin opens its own window), VST2, VST3, and CLAP UIs via embedded X11 windows. GTK3 is loaded only when a plugin with a GTK3 UI is opened, so it is not needed to run ZestBay.
- **Plugin presets** -- Save a plugin's settings as named presets, pick them from a dropdown on the plugin node, and apply them to any other instance of that plugin instead of re-entering every value. One preset per plugin can be the default, so new instances start from it. For LV2 plugins a preset also keeps the plugin's saved state (for example the LSP Mixer's channel names), not just the knob positions. See [Plugin Presets](#plugin-presets).
- **MIDI parameter control** -- Map hardware MIDI controllers to any plugin parameter with one-click learn. Continuous, toggle, and momentary modes with RT-safe processing.
- **Crash-safe plugin hosting** -- Every third-party plugin runs in its own `zestbay-plugin-host` process, so a plugin that crashes or quits only takes itself down. ZestBay names the plugin and how it stopped, restarts it, and if it keeps dying offers to restart it or keep it off. You choose what happens to its audio meanwhile: stay silent, pass through the plugin with its processing off, or connect around it. Plugin discovery runs in the background so startup isn't held up.
- **Per-plugin CPU load** -- A CPU usage window shows each plugin's DSP load over time, so you can see which effect is costing you.
- **Built-in level meters** -- Put a meter on any wire, or snap it onto a node's port so the level shows under the port's name, to see where sound is flowing and what is silent. See [Level Meters](#level-meters).
- **Quick wiring** -- Drag a plugin onto a wire to insert it into that connection (Ctrl+Z takes it out again), remove a plugin and the wires on either side are joined back up, and set a default node so app streams without a rule are routed there.
- **Auto-connect rules with learning and blocking** -- Manually connect two ports and ZestBay creates a patchbay rule; disconnect them and the rule updates. Block rules keep a source from ever reaching a target.
- **Subgraphs and virtual devices** -- Group a plugin chain into one block, reuse it as a template, offer it to apps as a microphone or speaker, and create virtual sinks and sources without editing PipeWire config.
- **Themes and wire styles** -- Five built-in palettes in dark and light, plus your own CSS themes that reload live, so ZestBay can follow pywal, matugen or any other generated colours. Draw wires curved, straight, stepped or as circuit traces that go around node cards and keep parallel wires in separate lanes. See [Themes](#themes) and [Wire styles](#wire-styles).
- **Full session persistence** -- Plugin instances, their parameters and state, on/off, bypass, wiring, MIDI mappings, subgraphs, virtual devices, layout, pins, viewport, window geometry, hidden nodes and rules all survive restarts.
- **System tray with start-minimized** -- Run ZestBay as a background service. It starts hidden, keeps your routing rules active, and shows the window when you click the tray icon.

### vs. Carla

Carla is a full-featured plugin host and JACK patchbay. The differences are about scope and integration:

- **PipeWire-native** -- ZestBay connects directly to PipeWire's native API, not through the JACK compatibility layer. Every PipeWire node (app streams, hardware devices, virtual sinks) appears naturally in the graph.
- **Lightweight and focused** -- ZestBay is a patchbay first. There is no transport, no MIDI sequencing, no rack view. Plugins do get one shared [tempo](#plugin-tempo) to sync to, but there is no play, stop or record. It hosts LV2, LADSPA, VST2, VST3, and CLAP plugins for inline effects processing with MIDI CC/note learn for hands-on parameter control from hardware controllers. If you need a full DAW-style plugin host environment with MIDI tracks and transport, use Carla. If you need persistent audio routing with inline effects and hardware knob control, ZestBay is simpler and faster to set up.
- **Presets live on the node** -- Carla keeps plugin settings in its project files. In ZestBay your session is saved automatically, and each plugin node also has its own named presets next to its On / UI / Params buttons. They are stored once per plugin and shared by every instance of it, with an optional default for new instances, so setting up the fifth copy of a mixer or EQ is one click instead of re-entering its values.
- **Hands-on recovery** -- A **Restart PipeWire** item in the menu restarts PipeWire, PipeWire-Pulse and WirePlumber when a device drops out or something wedges. ZestBay reconnects and restores its plugins and links by itself.
- **No runtime dependencies beyond Qt6, PipeWire, X11 and the LV2 libraries** -- No Python, no suil, no Qt5. GTK3 is optional and only needed for LV2 plugins whose UI is built with it. ZestBay ships its main binary, a small `zestbay-plugin-host` that runs each plugin in its own process without loading Qt, and a `zestbay-ui-bridge` helper that can run LV2 plugin UIs in a separate process.
- **Rust** -- Memory-safe core with lock-free DSP-to-UI communication. The RT audio callback uses raw pointers only where PipeWire's filter API requires it.

### vs. Helvum, PatchMatrix, and other GTK patchbays

- **LV2, VST2, VST3, and CLAP plugin hosting** -- Most PipeWire patchbays only visualize and connect. ZestBay can host plugins from all five plugin formats inline.
- **Plugin presets, MIDI control and per-plugin CPU load** -- These only make sense once plugins are hosted: save and reuse a plugin's settings across instances (with an optional default for new ones), drive parameters from a hardware controller, and see what each plugin costs. See [Plugin Presets](#plugin-presets) and [MIDI Parameter Control](#midi-parameter-control).
- **Subgraphs and virtual devices** -- Group a plugin chain into one reusable block, offer it to apps as a microphone or speaker, and create virtual sinks and sources from the UI.
- **Auto-connect and block rules** -- Define patterns that automatically wire things up when nodes appear, or keep them apart. Other tools require manual reconnection every time.
- **Qt6/QML** -- Native look and feel on KDE Plasma and other Qt-based desktops, with dark and light themes that follow the desktop, built-in palettes and [custom CSS themes](#custom-themes).

## Features

### Graph View

**The graph**
- Real-time PipeWire graph: devices, app streams, virtual sinks, plugins and subgraphs as node cards, colour-coded by kind; wires coloured by signal (audio, MIDI, video)
- MIDI bridge devices split into one node per device
- Plugins with many unused ports fold them into a "n more" row
- **Connected ports only**: the funnel icon in a node's header (shown when you hover a node with unused ports, or from its right-click menu) hides every unconnected port on that node; it lights up while active
- **Node colours**: right-click a node → Colour to give it one of the palette's colours (a thin strip on the card's left edge and a faint header tint)
- The node under the cursor is highlighted, and a node whose name is too long for its card shows the full name in a popup
- **Search** nodes and ports (Ctrl+F); non-matching nodes dim
- Status bar with node/link counts, a CPU sparkline and the rules state
- **Themes**: dark, light or follow the desktop, five built-in palettes and your own CSS (see [Themes](#themes))
- **Hide unnamed nodes** (Preferences › Advanced, on by default) leaves out nodes with no name of their own, such as pavucontrol's level-meter streams

**Moving around**
- Zoom with the wheel (0.25x-3.0x; pinch on a touchpad or touchscreen works too), scroll bars, Fit to view (Home), Frame selection (F) and Reset zoom
- **Scroll wheel: Zoom or Pan** (switch in the top bar, or Preferences): hold **Ctrl** to do the other one. Sideways scrolling (Shift+scroll, a tilting wheel or a sideways touchpad swipe) always pans, and touchpad scrolling pans in both modes; pinch or Ctrl+scroll to zoom
- **Drag on empty canvas: Pan or Select** (Preferences, or **W** on the canvas): pan by default, like a middle-drag, or draw a selection box like qpwgraph. Hold **Shift** to do the other one. The choice is remembered
- **Hold Space to pan from anywhere**: just move the mouse, no click needed, even over a node or in the middle of dragging a node or a wire, and you keep what you were doing. The canvas takes keyboard focus when the pointer is over it (unless you are typing in a text field), so Space works straight away
- A hint at the bottom of the canvas lists the Shift, Space and Ctrl shortcuts for the current modes and lights up while an override is on
- A **?** button at the bottom-right of the canvas, **?** and **F1** open a list of every shortcut (also in the menu: Keyboard shortcuts…)

**Wiring**
- Drag from a port to another port to connect. Wires highlight and can be clicked from a few pixels away, so you don't have to hit them exactly
- **Wire styles**: Curved, Straight, Stepped or Circuit, with optional gradient colouring (see [Wire styles](#wire-styles))
- Right-drag from one port to another to **block** the pair; blocked pairs are drawn as red dashed lines with a ⊘. Hover one to highlight it, click it to select it (Ctrl+click to add more) and press **Delete** to remove the rule that blocks it. A rule can cover several pairs; the toast says when removing it frees others too
- Drag a plugin onto a wire to insert it into that connection; Ctrl+Z takes it out again and puts the original wire back. A node never offers to drop onto its own wires, including those of a meter snapped onto it
- **Removing a plugin keeps the audio flowing**: when a plugin with as many audio inputs as outputs is removed, whatever fed its n-th input is wired to whatever its n-th output fed
- **Default node**: right-click a sink or plugin → Set as default; app streams without a rule, or whose rule targets are all missing, are routed there

**Selecting and editing**
- Select nodes and wires with a click, Ctrl+click or a selection box; boxes started with **Shift** or **Ctrl** add to the selection, **Ctrl+A** selects all nodes and wires. Neither a box nor Ctrl+A takes block lines, so Delete can't remove a rule by accident
- **Delete** disconnects the selected wires, removes the selected plugins, subgraphs and virtual devices (after a confirmation), hides the selected devices and app streams, and removes the selected block rules
- Arrow keys nudge the selected nodes one grid step
- **Undo / redo** (Ctrl+Z, Ctrl+Shift+Z) for node moves, Auto layout, wires you connect or disconnect, a plugin dropped onto a wire, snapping and unsnapping meters, and hidden nodes
- Drag nodes, alone or as a group; **snap to grid** (on by default, adjustable grid size) or Shift-drag to snap next to other nodes with a configurable gap
- **Pin** nodes so Auto layout never moves them; hide and unhide nodes
- Right-click menus for nodes, wires, block lines, ports and the canvas; right-click a port's name or pin to **rename** it or **disconnect** everything on it (see [Renaming nodes and ports](#renaming-nodes-and-ports))

**Layout and density**
- **Auto layout** follows the signal flow (and the grid): the button at the canvas's top-right, **L**, or the canvas menu. Pinned nodes stay put and the toast tells you how many did; **Shift+click / Shift+L** lays out pinned nodes too, and when every node is pinned it offers to do so
- **Hidden nodes stay out of the way**: hidden nodes, snapped meters included, are never obstacles or anchors when nodes are placed, and are never moved themselves, so nothing jumps because of a card you can't see
- **New nodes find a tidy spot**: a stream that a rule connects goes beside the node it is wired to, stacked with the others in that column; a node without wires goes with its own kind (sources left, sinks right) inside the part of the graph you are looking at. Only the newcomer moves, and only in its first seconds; anything you placed or pinned stays put. A new node pulses once, and if it appeared outside the view a marker at the edge points to it (click to go there)
- **Two densities** (toolbar, or Preferences › Graph), each Compact / Normal / Spacious or any pixel value:
  - **Graph density** (node spacing, 4–96 px): how far apart nodes are. It sets the room Auto layout and newly placed nodes leave around each node.
  - **Card density** (card row height, 16–32 px): how big the node cards are. Compact packs more nodes on screen, Spacious makes ports easier to hit; text sizes stay. Cards that end up overlapping are pushed apart (Ctrl+Z undoes it).

  The toolbar menus can re-space the whole graph with Auto layout.
- **Wrap tall columns** (Preferences › Graph, off by default): Auto layout splits a column with more nodes than the limit into a grid of side-by-side columns, so a long stack of apps or devices takes less height

### Wire styles

**Preferences › Graph › Wire style** sets how every wire is drawn; changes apply straight away.

| Style | How wires look |
|-------|----------------|
| Curved (default) | Smooth curves from port to port |
| Straight | A direct line |
| Stepped | Right angles; steers around node cards instead of running behind them |
| Circuit | Right angles with rounded corners, like traces on a circuit board; steers around node cards, and wires running side by side each get their own lane so bundles stay readable |

**Gradient wires** (Preferences › Graph, off by default) fades each audio wire from the source node's colour to the destination's. Set a node's colour from its right-click menu. MIDI and video wires keep their signal colours.

### Level Meters

ZestBay has its own level meters. A meter is a small built-in plugin (nothing to install) that passes audio through untouched and shows each channel's level as a bar right in the graph, so you can see where sound is coming from and which links are silent. There is no window to open.

<p align="center">
  <img src="docs/screenshots/meters-crop.png" alt="A meter card between Spotify and Media Sink, and meters snapped onto Daw Sink's inputs and the Microphone's output" width="720">
</p>

**Add a meter**
- Right-click empty canvas → **Add meter** → **1 channel (mono)**, **2 channels (stereo)**, 3, 4, 5, 6 or **8 channels (7.1)**. It appears where you clicked. Meters are not in Add plugin.
- Wire it by hand, or drag it onto a wire to splice it into that connection, like any plugin.
- Each row of the card is one channel: input pin, channel number, level bar, output pin. The bar shows the peak level from −60 to 0 dBFS: green up to −12 dBFS, amber up to −3 dBFS, red above. It falls back at 20 dB a second.
- A meter has no UI, presets or On/UI/Params buttons. Rename, hide, pin or group it like any other plugin; **Remove meter** (right-click) removes it and joins the wires it sat between.

**Snap a meter onto a port**

A meter can sit on either end of the wire it is on, so the level shows on the node you care about instead of on a card of its own.
- **Drag** the meter card onto the node that feeds it, or onto the node it feeds. While you drag, that node lights up with an accent ring and preview bars on the ports the levels will go to; let go to snap.
- Or right-click the meter → **Snap to source port** or **Snap to destination port**.

Snapped, the card is hidden and each channel's bar sits under the name of the port it snapped to. The meter is named after that place ("Daw Sink in meter", "Pianoteq 9 out 9-16 meter"); a name you gave it yourself is kept. The meter keeps running in PipeWire.
- **The snapped-to port stands for the meter's port.** Drag a new wire to or from it and the wire goes through the meter. Patchbay rules and the default node do the same: a rule or default that connects to that port connects through the meter, and a wire through the meter counts as a wire to the port.
- **Wires that skip the meter are dashed.** Any other wire on that port, one that does not pass through the meter, is drawn dashed. Connect the same pair again and the dashed wire is replaced by one through the meter (one undo step).
- **What can snap:** snapping to the source needs each channel to be fed by one port; snapping to the destination needs each channel to feed one port. Otherwise the menu item is greyed out and no node lights up while you drag.

**Meter a whole node**

Right-click any node → **Meter inputs (n)** or **Meter outputs (n)**. ZestBay adds one meter for every (up to) 8 of its audio ports (two ports get a stereo meter, Pianoteq's 16 outputs get two 8-channel meters), snaps them onto the node and moves every wire on those ports onto the meters, so the audio goes through them without a gap. Ports with nothing connected are metered too.

<p align="center">
  <img src="docs/screenshots/node-meters-crop.png" alt="Daw Sink's node menu: Unsnap meter, Remove snapped meter, Meter inputs (2), Meter outputs (2)" width="430">
  <img src="docs/screenshots/meter-menu-crop.png" alt="The canvas menu with the Add meter submenu open" width="300">
</p>

**Take meters off again**
- Right-click the node a meter is snapped onto → **Unsnap meter** (or **Unsnap n meters**) brings the cards back where they were; **Remove snapped meter(s)** removes them and rejoins the wires.
- Right-click empty canvas → **Unsnap all n meters**. **Unhide all** also brings them back.
- **Ctrl+Z** undoes a snap or an unsnap.
- If the port a meter is snapped to goes away (its wire removed, the device unplugged), the meter stays snapped. After a few seconds its card shows again so you can still reach it, and it goes back under the port by itself once the wire is back (the device returns, PipeWire restarts). Right-click the card → **Unsnap meter** to keep it as a card.

**Good to know**
- A meter costs next to nothing: one peak per channel per audio cycle. The **CPU usage** window lists all meters as one **Meters (n)** row; click it to see each meter under it.
- Snapped meters are saved with the session (`docked-meters.json`) and come back snapped after a restart.
- Meters snapped to a source and to a destination look the same on the wires: lines are drawn straight from the source port to wherever the meter sends audio.

### Plugin Hosting (LV2, LADSPA, VST2, VST3, CLAP)
- Browse, search, and filter all installed plugins by name, author, category, format or URI/ID; hide incompatible ones
- **Faster startup**: saved plugins can restore without waiting for discovery, while plugin scanning runs in the background with up to four isolated scan processes at a time for VST2, VST3, and CLAP
- One-click instantiation as real PipeWire filter nodes with RT-safe audio processing
- 25 recognized plugin categories (Compressor, EQ, Reverb, Delay, etc.)
- Parameters window: sliders and toggles, per-parameter reset, MIDI learn
- **Manage plugins** window: every active plugin with its parameters, on/off and bypass state and Reset params
- Native plugin UI support:
  - **LV2**: GTK3 and X11 UIs, hosted directly without suil, and KXStudio external UIs (x42 meters, Carla, Yoshimi, ...), which open their own window. When a plugin has several UIs, ZestBay picks GTK3, then X11, then an external UI. UIs that don't need direct access to the plugin instance run in the separate `zestbay-ui-bridge` process, so a crashing UI can't take ZestBay down; whether a UI needs that access is read from that UI's own description. GTK3 is loaded the first time a GTK3 UI opens; without it installed, only that plugin's UI fails to open. Qt5, GTK2 and GTK4 LV2 UIs are not supported: use the plugin's generic controls, or its X11 or external UI when it has one
  - **VST2**: Embedded X11 editors with idle callbacks and resize support
  - **VST3**: Embedded X11 windows with IPlugFrame resize support
  - **CLAP**: Embedded X11 windows with GUI resize and timer support
- Multiple simultaneous native plugin UIs
- Separate On and Bypass buttons per plugin instance: On is a hard on/off (off = silent), Bypass lets audio pass through unprocessed; rename plugins and their ports (see [Renaming nodes and ports](#renaming-nodes-and-ports))
- Plugin state (parameters, on/off, bypass, LV2 state, VST2/VST3/CLAP state, connections) persisted across sessions
- **Persistent LSP input names**: rename channels in an LSP Mixer LV2 editor and the names appear on the corresponding node input ports within about a second. Names are saved with the plugin state and restored after restarting ZestBay. Stereo channels show L/R suffixes; routing keeps its stable port identifiers.
- **Crash protection**: each plugin runs in its own process. If one crashes or exits, ZestBay restarts it and says which plugin stopped and how; if it stops twice within 30 seconds ZestBay stops restarting it and you can restart it or keep it off. **Preferences › General › When a plugin keeps crashing** decides what happens to the audio routed into it: **Stay silent** (the default) keeps it muted instead of falling back to another device; **Bypass** starts the plugin once more with its processing switched off, so audio passes through its node unchanged and the plugin's own audio code is not run (it shows as *crash bypass* in Manage plugins, where **Run again** switches it back on); **Direct** leaves it stopped and connects whatever fed it straight to where its output went, using your patchbay rules, and undoes that when the plugin runs again. If a bypassed plugin still crashes it is stopped and connected around instead. Bypass and Direct let unprocessed audio through, so keep Stay silent when a limiter, gate, noise suppressor or gain plugin is what protects your ears or your stream
- **Presets** per plugin: save a plugin's settings once and reuse them on any other instance (see [Plugin Presets](#plugin-presets))
- **CPU usage** window: per-plugin DSP load over time; all [level meters](#level-meters) share one **Meters (n)** row, which you click to see each one. A plugin that took longer than one audio cycle gets an **over budget** line with how often it happened and its worst cycle, and `zbctl plugin show` reports the same count
- **Latency compensation**: some plugins put their sound slightly behind. When sound splits through several plugins and meets again, the quicker route is held back so both arrive together; a single chain is never delayed. The **CPU usage** window and `zbctl plugin show` give each plugin's latency and how long it is held back. ZestBay can only hold back sound that passes through a plugin, so `zbctl status` names any place a wire without one arrives early. Switch it off under **Preferences → Advanced → Keep parallel plugins in time**
- **Slow, deep sound protection**: some USB devices in the Pro Audio profile slow down and drop in pitch when they follow another device's clock and PipeWire's buffer is too large for them. ZestBay spots this, lowers PipeWire's `clock.max-quantum` while the device is at risk, and shows a notification. The limit applies to all audio; your old value returns about ten seconds after the risk is gone. If you change the maximum yourself while it is limited, ZestBay leaves it alone. Switch it off under **Preferences → Advanced → Stop devices playing slow and deep**
- Optional "Let idle devices sleep" (passive effects) so a device linked only through plugins can suspend

### Plugin Tempo
Tempo-synced plugins (delays, tremolos, LFO filters, gates, arpeggiators) follow one shared tempo. The tempo button in the toolbar shows it, for example **120 BPM · 4/4**; click it to type a BPM (20 to 400), step it with **−** / **+** or the arrow keys, tap it in with **Tap**, or pick a time signature.

- Every plugin format gets it: CLAP and VST3 through their transport info, VST2 through its time info, and LV2 through `time:Position` (for plugins that ask for it) and through control ports marked as tempo, time signature or beat. LADSPA has no notion of tempo.
- Plugins are always told the music is playing, with a beat position counted from the audio clock, so synced LFOs and arpeggiators run. Every plugin shares the same beat grid. Changing the tempo moves the beat position once.
- **Follow the PipeWire graph tempo** (on by default): when another app puts a tempo on the PipeWire graph, plugins use that instead and the button turns the accent colour. Only the tempo and time signature are taken from it, not its position.
- This is only a tempo for plugins. There is no play, stop, record, timeline or MIDI clock.
- The tempo is saved with the [session](#sessions), and can be set over [OSC](#osc-remote-control) and with [`zbctl tempo`](#zbctl-command-line-control).

### Renaming nodes and ports

**Nodes.** Right-click a plugin → **Rename…** (a subgraph: **Rename / edit…**; a virtual device: **Edit virtual device…**). The dialog opens with the name selected, so just type the new one. The name is saved, shows in the graph, in the **CPU usage** window and in the tray, and the plugin's saved links follow it.

**Ports of plugins.** Right-click a port's **name** (or its pin, without dragging) on a plugin node → **Rename port…**. An empty name restores the original. Renamed ports keep their place in the list, and links are unaffected. Port names are saved with the plugin in `plugins.json`, so they come back after a restart, and they can be saved with a preset:
- Saving a preset also saves the plugin's port names. Applying a preset that has names sets them; a preset saved without any (including every preset from before this feature) leaves your names alone.
- A preset shows the modified `*` marker when its saved port names differ from the plugin's.
- **Ctrl+S** writes every plugin's current settings, port names included, back into the preset it has selected, for the plugins that differ from it. Plugins with no preset selected are skipped; nothing new is created.

Only plugin ports can be renamed (device and stream ports are named by their owners). The same port menu has **Disconnect**, which removes every link on that port; right-dragging from a pin still draws a block wire.

### Plugin Presets

A preset is a named snapshot of one plugin's settings. Set a plugin up once, save it as a preset, and from then on every other instance of that plugin, in this session or a later one, can get the same settings from the dropdown instead of you dialing every value in again. Typical uses: several LSP mixers or compressors that should start the same, a favourite EQ curve, or a few alternative setups of one plugin to switch between.

Every plugin node has a preset row above the **On / UI / Params** buttons: a dropdown showing the selected preset, and a **Save** button.

**Using presets**
1. Set the plugin up the way you want it (in its own window or in **Params**).
2. Press **Save**, type a name, and press **Save as new preset**. The new preset is now selected on that node.
3. Add another instance of the plugin (or open a different one) and pick the preset from its dropdown. All the values are applied at once.

**The dropdown**
- Pick a preset from the list to apply it to this plugin. The selected one is checked.
- **New preset (reset to defaults)** puts the plugin back to the plugin's own defaults, including its saved state, and deselects the preset. Set it up again and press **Save** to make a new one.
- **Set "name" as default** makes the selected preset the plugin's default: a new instance of that plugin starts from it right away (marked with a `★` in the list). **Clear default** undoes that. Plugins restored when ZestBay starts keep their own saved settings, not the default.
- **Delete "name"** removes the selected preset.

**Saving**
- Typing a new name in **Save** creates a new preset. Typing the name of an existing preset replaces it (the button then reads **Replace preset**).
- When a preset is selected, **Update "name" with the current settings** in the Save dialog overwrites it directly.
- A `*` after the preset name means the plugin's settings no longer match the preset, because you changed a value or moved a mapped MIDI control. Open the dropdown to see what changed (a greyed-out "Changed: ..." line). Save to update the preset, or pick it again to go back to it.

**What a preset contains**
- All the plugin's parameter values.
- For LV2 plugins, the plugin's saved state too, which is where things that aren't ordinary parameters live, such as the **LSP Mixer's channel names**. Applying a preset with state re-creates the plugin in place (same name, same links), with a brief audio gap. Files the plugin keeps for its state (written through the LV2 state path features) are copied into the preset and into the target instance when the preset is applied. Those per-instance state folders under `~/.config/zestbay/plugin-state/` are not deleted when a plugin is removed.
- CLAP, VST3 and VST2 presets hold parameter values only.
- Presets also hold the plugin's [port names](#renaming-nodes-and-ports).

Presets are kept per plugin, so a preset made for one plugin never shows up on another, and every instance of that plugin shares the same list. They are stored in `~/.config/zestbay/presets.json`. To use your presets on another machine, copy that file.

### MIDI Parameter Control
- Map any MIDI CC or note message to any plugin parameter across all plugin formats (LV2, LADSPA, VST2, VST3, CLAP)
- **MIDI Learn**: click Learn on a parameter, move a knob or press a key on your controller, done
- On/off parameters have a **Momentary** switch under each binding. Off (the default), each press switches the parameter on or off; on, the parameter is on only while the button is held
- Three mapping modes:
  - **Continuous**: CC 0-127 mapped linearly (or logarithmically for log-scale parameters) to the parameter range
  - **Toggle**: each press (CC > 63) flips the parameter between min and max
  - **Momentary**: parameter follows the controller state (on while held, off when released)
- Per-device mappings: bind different parameters to different MIDI controllers simultaneously
- Channel-specific or any-channel matching
- **MIDI mappings** window listing every mapping; conflicts are detected and can be reassigned
- RT-safe processing: MIDI is parsed and applied to parameter atomics directly in the PipeWire audio callback with no locks on the audio path
- Mappings persisted across sessions; mappings for an unplugged controller wait until it returns

### Keyboard Parameter Control
Every plugin parameter also has a **KEY** button next to **MIDI**. Press it, then press a key or a combination, and that key controls the parameter from any window.

- **On/off parameters:** each press switches the parameter. Turn on **Momentary** under the binding to have it on only while the key is held, for example for push to talk with the [Zestins](#zestins-zestbays-own-lv2-plugins) Push to Talk plugin. A momentary parameter always starts off when a session opens.
- **Other parameters:** choose what the key does first: step up, step down, set the value the parameter has now, or set that value while held and go back when released. A parameter can have several keys.
- **Your desktop assigns the key.** ZestBay asks through the XDG GlobalShortcuts portal, so your desktop may ask you to confirm, and you can change the key in its shortcut settings. On Hyprland, add the line ZestBay shows under the binding to your config, for example `bind = , F9, global, zestbay:zestins-push-to-talk-talk`.
- Without the portal, bind the key to [`zbctl param`](#zbctl-command-line-control) instead.

Keys are saved with the session in `key_bindings.json`.

### Volume Control
Any node with a volume can be driven from the mixer, the tray, the keyboard and `zbctl`, and that includes plugins.

- **A plugin's volume:** in a plugin's parameter window, press **VOL** on the parameter that should act as its volume (for example the Output volume of LSP Loudness Compensator). ZestBay works out from the parameter how the 0–100% volume maps onto it: a decibel control (100% is 0 dB, with the same curve PipeWire uses for its own volumes), a linear gain (100% is 1.0) or, for anything else, its whole range. To override that, use `zbctl plugin volume PLUGIN --scale db|gain|range`; dB is only used for parameters that go below 0. The plugin then gets a volume row on its node and a fader in the mixer.
- **What 100% is:** under the plugin's volume row in the parameter window, **100% is** sets the parameter value the volume reaches at the top, in the parameter's own unit. For LSP Loudness Compensator, set it to −12 dB and the whole volume range sits below −12 dB; the volume and dB readouts then show the plugin's real level. Clear it to go back to the default (0 dB, a gain of 1.0, or the top of the range). With `zbctl`: `--max -12`, or `--max default`.
- **What mute does:** pick it next to **Mute** in the same row. **Lower** sets the volume parameter to its lowest value, **Off** switches the plugin off (silent, like its **On** button), **Both** does both. **Also flip…** additionally flips one of the plugin's own on/off switches while muted (for example a plugin's Enabled or Mute switch) and flips it back when unmuted. With `zbctl`: `--mute-mode lower|off|both` and `--mute-switch PARAM|none`.
- **Master volume:** right-click any node with a volume and choose **Master volume** (or use the Master switch in a plugin's parameter window). Scrolling on the ZestBay tray icon changes it, middle-click mutes it, and the tray tooltip and menu show it. When no node is marked, the [default node](#patchbay-rules) is used.
- **Volume icons in the tray:** right-click a node and choose **Volume icon in tray** to give it its own tray icon. Its title and tooltip carry the node's name and level. Scroll it to change the volume, click (or middle-click) it to mute, and use its menu to show ZestBay or remove the icon.
- **Telling tray icons apart:** each icon has its own style, colour and letter. Pick them from the icon's own menu (**Icon style**, **Icon colour**, **Show first letter**) or by right-clicking the node › **Tray icon**. Styles for playback are Speaker (waves show the level), Headphones and Studio monitor; for capture, Microphone, Studio mic and Headset. Those five fill up with the level. Sources start as a microphone and everything else as a speaker. Colours are the two-tone Zest default or one of ten others, and `zbctl tray NODE --color '#3b82f6'` takes any hex colour. The letter sits in a corner badge and is the first letter or digit of the node's name; `zbctl tray NODE --letter K` picks a different one. Muted or silent icons show a cross or a slash.
- **Global volume keys:** turn on Preferences › Master volume › Global volume shortcuts. ZestBay asks the desktop (through the XDG GlobalShortcuts portal) for Master volume up, down and mute shortcuts and suggests the volume keys. Plasma already uses those keys for its own volume, so assign them to ZestBay in System Settings › Shortcuts. On Hyprland the shortcuts show up in `hyprctl globalshortcuts`, and you bind them in `hyprland.conf`:

  ```
  bindl = , XF86AudioRaiseVolume, global, zestbay:master-volume-up
  bindl = , XF86AudioLowerVolume, global, zestbay:master-volume-down
  bindl = , XF86AudioMute, global, zestbay:master-volume-mute
  ```

  On desktops without the portal (or if you want the key to repeat while held), bind the keys to `zbctl master +5%`, `zbctl master -5%` and `zbctl master --mute` instead, for example `bindel = , XF86AudioRaiseVolume, exec, zbctl master +5%` on Hyprland.
- **Volume pop-up:** changing a volume from the tray icons, the volume shortcuts or `zbctl master` shows the node's name, its new level as a bar and the node's tray icon (a speaker unless you picked a style). On KDE Plasma it looks like Plasma's own volume display; elsewhere it is a notification. It updates in place while you keep scrolling. Turn it off in Preferences › Master volume › Volume pop-up.
- Levels show in percent by default. Turn on Preferences › Master volume › Show volumes in dB to see decibels instead on nodes, in the mixer, in the tray and in the pop-up (100% is 0 dB; hardware volumes show the device's own dB).
- **Remember hardware volume:** some devices, wireless headset dongles in particular, come back at a low hardware volume every time they reconnect. Turn on Preferences › Master volume › Remember hardware volume and ZestBay puts each device's hardware volume (the HW bar) back to the level it last had, both when the device reconnects and when ZestBay starts. Turning it on starts from the levels the devices have at that moment; changes made afterwards, in ZestBay or anywhere else, are remembered. A device that already shows the right level is sent it again, because some play quietly while reporting full volume. The levels are kept in `hw_volume.json`, for all sessions.
- The step for a scroll notch or key press is set in Preferences: 5% by default, or 2 dB while volumes show in dB. dB steps snap to whole steps (−6, −4, −2, 0 dB) and stepping below −60 dB goes silent. Tray hosts disagree on which way is up: ZestBay follows KDE's convention on Plasma and LXQt and the GTK one everywhere else (Waybar, swaybar, GNOME). If scrolling feels backwards, turn on Preferences › Master volume › Reverse tray scroll. The marked nodes and plugin volumes are saved with the session in `volume.json`.

### Supported LV2 Extensions
ZestBay provides a comprehensive set of LV2 host features, allowing it to load the vast majority of LV2 plugins:

| Extension | URI | Description |
|-----------|-----|-------------|
| URID Map | `http://lv2plug.in/ns/ext/urid#map` | Map URIs to integer IDs for RT-safe use |
| URID Unmap | `http://lv2plug.in/ns/ext/urid#unmap` | Reverse-map integer IDs back to URI strings |
| Worker | `http://lv2plug.in/ns/ext/worker#schedule` | Non-RT worker thread for heavy operations (file I/O, allocation) |
| State | `http://lv2plug.in/ns/ext/state#makePath` | Plugin state save and restore |
| Log | `http://lv2plug.in/ns/ext/log#log` | Structured logging with LV2 log levels routed to the host log system |
| Options | `http://lv2plug.in/ns/ext/options#options` | Expose host options (block length, sequence size, sample rate) to plugins |
| Buf-Size | `http://lv2plug.in/ns/ext/buf-size#boundedBlockLength` | Advertise bounded and fixed block length capabilities |
| Data Access | `http://lv2plug.in/ns/ext/data-access` | Provide plugin extension data to UIs |
| Instance Access | `http://lv2plug.in/ns/ext/instance-access` | Provide direct plugin instance handle to UIs |
| Resize Port | `http://lv2plug.in/ns/ext/resize-port#resize` | Port buffer resize requests (stub -- returns ERR_NO_SPACE) |
| URI Map | `http://lv2plug.in/ns/ext/uri-map` | Deprecated URI mapping for legacy plugin compatibility |

### Patchbay Rules
- **Auto-learn**: connect ports by hand and a rule is created; disconnect them and the rule is updated (can be turned off)
- Glob pattern matching for source and target node names (`*`, `?`), optionally limited to a node type
- Per-port-pair mappings with heuristic fallback (channel name, position)
- **Exclusive mode**: a source with rules is kept to exactly the connections its rules allow; turned off, rules only add links and never remove any
- **Block rules**: right-click a wire → Block this connection, select wires → Block selected links, or right-drag from one port to another. A blocked source never reaches the target: not by rules, the default node or by hand. Blocked pairs are drawn as red ⊘ lines; hover one to highlight it, click it to select it and press Delete (or right-click it → Remove block) to remove the rule
- Rules dialog: filter, enable/disable or delete each rule, add connect or block rules with quick-fill from existing node names
- **Backups**: save named backups of the rule set and restore them
- Snapshot current connections as a complete rule set
- Configurable settle time before rules are applied after graph changes
- Rules on/off and Exclusive mode from the menu and the tray; Apply rules now from the menu

### Subgraphs and Virtual Devices
- **Group** plugins into a subgraph (select them → right-click → Group into subgraph…) with a chosen number of inputs and outputs and optional MIDI; wires from outside are rerouted through it without dropping audio, and rules move with them
- **Start empty**: right-click the canvas → New empty subgraph… creates one with only its inputs and outputs, placed where you clicked; open it and add plugins
- **Open** a subgraph (button on its card, or double-click) to edit the plugins between its Input and Output nodes; Escape goes back one level
- **Nest** subgraphs: inside a subgraph you can group plugins, start an empty subgraph, duplicate one or insert a template, as deep as you like. The path at the top left (Main › Outer › Inner) shows where you are, each name is a button, and zoom and position are remembered per level
- **Edit** name, channels, MIDI and device options; **Ungroup** moves its plugins and nested subgraphs up one level; **Delete** removes it with everything inside, nested subgraphs included, after showing how much that is
- **Show as a device**: the subgraph's input can be an output device apps play into, its output an input device apps record from (e.g. a "Mic Chain" microphone you pick in Discord). Top-level subgraphs only; a nested one is wired inside its parent
- **Templates**: save a subgraph (plugins, nested subgraphs, settings, wiring, layout) and insert it again from Add plugin › Subgraphs, or Duplicate it
- **Virtual devices**: create virtual sinks and sources (like "Comms Sink") from the canvas menu instead of PipeWire config; edit or remove them from their node menu. They exist while ZestBay runs; a name another device already uses is skipped

### Sessions

A session is one complete setup: its plugins (with state, presets selection and port names), links, patchbay rules, subgraphs, virtual devices, MIDI mappings, node layout, pins, hidden nodes, default node and view. Keep several (for example "studio", "live" and "streaming") and switch between them without restarting.

- **Pick one** from the dropdown in the toolbar, between the ZestBay name and the search field. **New session…** creates an empty one and switches to it. The dustbin on a row deletes that session after a confirmation; the open session can't be deleted. Preferences › Session has the same list with switch and delete buttons.
- **Switching is live.** ZestBay saves the open session, stops its plugins and virtual devices, then loads the other one the way startup does. Audio through ZestBay's plugins stops for a few seconds. It refuses while ZestBay is still starting up. The new session's patchbay rules apply as soon as it opens, so with **Exclusive mode** on, links the new rules don't allow are removed.
- **Open one from the command line** (for that run only; it doesn't change which session opens by default):

  ```sh
  zestbay --session studio                 # ~/.config/zestbay/sessions/studio/, created if missing
  zestbay --profile studio                 # the same
  zestbay --session-path /path/to/folder   # use any folder as the session
  zestbay --list-sessions                  # print the saved sessions
  ```

  Without either, ZestBay opens the one you last switched to (remembered in `current_session`), otherwise `default`.
- **Where they live:** one folder per session in `~/.config/zestbay/sessions/<name>/`, so the list of sessions is the list of folders and you can copy, back up or share one with a file manager. Names are plain folder names: no slashes, not starting with a dot.
- **Shared by every session:** preferences, window size, OSC settings, **presets** (`presets.json` and its files) and the subgraph templates.
- **First run after updating:** your existing files are copied into the `default` session. The old files stay where they were.
- **Over OSC:** `/zestbay/session/load "name"` switches session, `/zestbay/sessions` lists them (see below).

### Session managers (RaySession, NSM, Agordejo)

ZestBay works as a client of any session manager that speaks the [NSM protocol](https://new-session-manager.jackaudio.org/api/index.html): RaySession, New Session Manager (`nsmd` with `nsm-legacy-gui`) and Agordejo. The session manager starts ZestBay next to your other programs, such as guitarix, non-mixer-xt or a DAW, and saves, reopens and closes them all together.

- **Add it:** in RaySession, *Add Executable* and type `zestbay`. In NSM or Agordejo, add a client with the executable `zestbay`. Nothing else to set up: ZestBay sees `NSM_URL` and joins in.
- **Where it saves:** the session manager gives ZestBay its own folder inside the session (for example `<session>/ZestBay.nABCD/`), and ZestBay uses that folder as its session: plugins with their state, links, patchbay rules, subgraphs, virtual devices, MIDI mappings, volumes, layout and view. Your preferences, presets, themes and subgraph templates stay shared in `~/.config/zestbay/`.
- **Saving:** saving in the session manager saves ZestBay too. Closing the session stops ZestBay straight away, as the protocol asks.
- **The window:** ZestBay has an optional window. Show or hide it from ZestBay's entry in the session manager. It starts hidden the first time, and after that it reopens the way it was when the session was last saved. Closing the window only hides it.
- **Sessions:** ZestBay's own session switcher is turned off while a session manager runs it, and so is `zbctl restart`. Switch sessions in the session manager; it restarts ZestBay with the other session's folder. `zbctl status` shows which session manager runs ZestBay.
- **Run one ZestBay:** quit your usual ZestBay before you open a session that contains one. Two copies would both host plugins and enforce patchbay rules on the same graph.

### OSC Remote Control

Control plugins and volumes from another program or device (TouchOSC, a script, `oscsend`, a stage controller) over UDP. Links are not controllable by design.

Turn it on in **Preferences › Remote control (OSC)**:
- **Enable OSC**: off by default; takes effect immediately.
- **UDP port**: 9000 by default (1024-65535).
- **Accept from other devices**: off by default, so only programs on this computer can reach it. There is no password; turn it on only on a network you trust.

**Naming.** `<plugin>` is the plugin's name as shown in ZestBay, in lowercase with every run of other characters turned into `_`: "Reverb 1" is `reverb_1`, "LSP Compressor (stereo)" is `lsp_compressor_stereo`. The plugin's stable id also works. `<param>` is the parameter's symbol, its name in the same lowercase form, or its port index. `<node>` is a node's name in the same lowercase form (`firefox`, `media_sink`), its type and name together (`sink_headphones`, `streamout_firefox`, for when a sink and a source share a name), or its id; a plain name that matches both prefers the output. A plugin with a [volume parameter](#volume-control) is a node too. Ask ZestBay for the exact names with the query messages below.

| Address | Arguments | Effect |
|---------|-----------|--------|
| `/zestbay/plugin/<plugin>/enable` | `1` / `0` (none = on) | Turn the plugin hard on or off (off = silent: no audio or MIDI passes) |
| `/zestbay/plugin/<plugin>/bypass` | `1` / `0` (none = bypassed) | Bypass the plugin or not (bypassed = audio and MIDI pass through unprocessed) |
| `/zestbay/plugin/<plugin>/toggle` | none, or `1` | Flip on/off. A `0` is ignored, so a button that sends 1 on press and 0 on release toggles once |
| `/zestbay/plugin/<plugin>/param/<param>` | number | Set the parameter in its own range; clamped to its minimum and maximum |
| `/zestbay/plugin/<plugin>/param/<param>/normalized` | number 0.0-1.0 | Set the parameter as a fraction of its range |
| `/zestbay/plugin/<plugin>/preset` | string | Apply a saved preset by exact name (same as picking it in the UI, including saved state and port names) |
| `/zestbay/node/<node>/volume` | number 0.0-1.0, or none | Set the node's volume (the same 0-100% as the sliders and `zbctl volume`); with no argument, reply with it |
| `/zestbay/node/<node>/mute` | `1` / `0`, or none | Mute or unmute; with no argument, toggle |
| `/zestbay/master/volume` | number 0.0-1.0, or none | Set the [master volume](#volume-control); with no argument, reply with it |
| `/zestbay/master/step` | number | Change the master volume by that many steps (the volume step in Preferences, 5% by default); negative goes down |
| `/zestbay/master/up`, `/zestbay/master/down` | none, or `1` | One step up or down. A `0` is ignored, so a push button steps once per press |
| `/zestbay/master/mute` | `1` / `0`, or none | Mute or unmute the master volume; with no argument, toggle |
| `/zestbay/tempo` | number, or none | Set the [plugin tempo](#plugin-tempo) in BPM; with no argument, reply with it |
| `/zestbay/tempo/tap` | none, or `1` | One tap of tap tempo. A `0` is ignored, so a push button taps once per press |
| `/zestbay/session/load` | string | Switch to another session, live |
| `/zestbay/plugins` | none | Query: list the plugins |
| `/zestbay/plugin/<plugin>/params` | none | Query: list the plugin's parameters |
| `/zestbay/nodes` | none | Query: list the nodes that have a volume |
| `/zestbay/sessions` | none | Query: list the sessions |

Numbers can be sent as float, int, double or boolean. Bundles are accepted.

**Replies.** Queries are answered to the address and port the request came from:
- `/zestbay/plugin <plugin> <name> <enabled 0|1> <bypassed 0|1>`, one message per plugin
- `/zestbay/param <plugin> <symbol> <name> <value> <min> <max>`, one per parameter
- `/zestbay/node <node> <name> <volume 0.0-1.0> <muted 0|1>`, one per node with a volume
- `/zestbay/volume <node> <volume> <muted 0|1>` and `/zestbay/master <name> <volume> <muted 0|1>` for the volume queries
- `/zestbay/tempo <bpm> <beats per bar> <beat unit>` for the tempo query: the tempo plugins are using right now
- `/zestbay/session <name> <open 0|1>`, one per session
- `/zestbay/error <message>` when `/zestbay/session/load` fails (unknown session, already open, still starting up)

**Examples** (with `oscsend` from liblo):

```sh
oscsend localhost 9000 /zestbay/plugin/reverb_1/enable i 0            # switch the reverb off
oscsend localhost 9000 /zestbay/plugin/comp/param/threshold f -18.0  # set a value
oscsend localhost 9000 /zestbay/plugin/comp/param/threshold/normalized f 0.5
oscsend localhost 9000 /zestbay/plugin/comp/preset s "Vocal"
oscsend localhost 9000 /zestbay/node/firefox/volume f 0.4         # Firefox at 40%
oscsend localhost 9000 /zestbay/master/step i -1                   # master volume one step down
oscsend localhost 9000 /zestbay/master/mute                        # toggle the master mute
oscsend localhost 9000 /zestbay/tempo f 128                         # plugins sync to 128 BPM
oscsend localhost 9000 /zestbay/session/load s "live"
```

**Good to know.** Messages are applied on ZestBay's UI timer (100 ms by default; Preferences › Timing, minimum 16 ms), and a parameter or volume sent repeatedly within one tick only counts once, so a fast fader doesn't pile up. Master volume changes show the [volume pop-up](#volume-control). Parameter changes are saved like changes made in the UI. While a session switch is in progress other messages are ignored.

### zbctl: command-line control

`zbctl` controls a running ZestBay from a terminal or a script, the way `wpctl` does for PipeWire. It talks to ZestBay over a private socket (`$XDG_RUNTIME_DIR/zestbay/control.sock`, readable only by you), so it works without turning on OSC and nothing is reachable from the network. Every command goes through the same code as the GUI, so a link made with `zbctl` learns a rule just like one dragged on the canvas.

```sh
zbctl status                                   # session, rules, plugins, graph, CPU
zbctl nodes                                    # every node, with volume (* = default node)
zbctl node Speakers                            # one node with its ports and links
zbctl links

zbctl connect "Firefox" "Media Sink"           # node to node: channels paired in order
zbctl connect "Firefox:output_FL" "Media Sink:playback_FL"
zbctl disconnect "Firefox" "Media Sink"        # everything between them (or a link id, or one node)

zbctl volume "Media Sink" 40%                  # also 0.4, +5%, -5%, +2dB, -2dB, =-6dB; --hw for the device's own volume
zbctl mute Speakers                            # toggles; or: on / off
zbctl plugin volume "LSP Loudness" volume      # use a plugin parameter as the plugin's volume; --scale db|gain|range, --clear
zbctl plugin volume "LSP Loudness" --max -12 --mute-mode both   # 100% is -12 dB; mute lowers it and switches the plugin off
zbctl master +5%                               # the master volume; -5%, +2dB, --mute [on|off], --set NODE, --clear
zbctl tray "Media Sink" on                     # a volume icon in the tray for that node; zbctl tray lists them
zbctl tray "USB Mic" --style studio-mic --color blue --letter auto   # how that tray icon looks
zbctl default "Sink:Speakers"                  # where new streams go; --clear to unset

zbctl tempo 128                                # the plugin tempo; +2, -0.5, --signature 7/8, --follow [on|off], --tap

zbctl plugins                                  # loaded plugins with their OSC keys
zbctl plugins search compressor --format lv2   # the installed catalog
zbctl plugin add "Zestins EQ"                  # by name or URI
zbctl plugin bypass zestins_eq                 # enable, disable, toggle, bypass, unbypass, start, ui, show, remove
zbctl param zestins_eq                         # list parameters
zbctl param zestins_eq low_gain -6             # set: number, +n/-n, n%, min, max, default, on, off, toggle
zbctl param zestins_push_to_talk live --follow # read a plugin output, printed again each time it changes
zbctl plugin learn zestins_eq low_gain         # the next MIDI control you move drives that parameter; --cancel to stop waiting
zbctl preset zestins_eq                        # list presets; give a name to load it, add --save to save

zbctl rules                                    # list rules; on, off, toggle, exclusive [on|off], apply
zbctl rule disable 3f2a                        # one rule by id (or the start of it); enable, toggle, remove
zbctl sessions                                 # and: session switch|create|delete <name>
zbctl vdev add "Comms Sink"                    # --source for a microphone, --channels N; vdev set, vdev remove

zbctl show | hide | toggle                     # the window
zbctl restart                                  # same session, options and window state; waits for it
zbctl quit
```

- **Names:** a node can be given by id, name, its ZestBay key (`Sink:Speakers`) or a unique part of its name. When a virtual device's sink and its loopback share a name, `connect` picks the right side and other commands pick the device. A port is `Node:port`, using the port name, its channel (`FL`) or its id. A plugin is its name, its OSC key or its node id.
- **Plugin outputs:** on/off, whole-number and choice outputs of LV2 and LADSPA plugins, such as **Live** on Push to Talk or **Open** on the Gate, are listed by `zbctl param` and can be read but not set. Meters are left out. Each one is also a property on the plugin's PipeWire node, `zestbay.output.<symbol>`, updated when it changes, so any PipeWire tool can follow it without ZestBay's socket (`pw-mon`, or `pw-dump -m` for JSON). For a status bar or an on-air light: `zbctl --json param zestins_push_to_talk live --follow | jq --unbuffered '.param.value'` prints the new value on each change.
- **Scripts:** `--json` prints the reply as JSON. Exit status is 0 on success, 1 when ZestBay refuses, 2 for a usage error and 3 when ZestBay isn't running.
- **Several setups:** a ZestBay started with `--config-dir` gets its own socket; point `zbctl` at it with the same `--config-dir` (or `ZESTBAY_CONFIG_DIR`), or with `--socket`.
- **One ZestBay at a time:** starting `zestbay` again while it runs shows the running window instead (unless `--hidden`), and `zestbay --session live` switches the running one to that session.
- `zbctl completions bash|zsh|fish` prints a completion script; packages install them.

### Themes

Two settings in **Preferences › Appearance** decide how ZestBay looks:

- **Theme**: System (follows the desktop's colour scheme), Dark or Light.
- **Palette**: the colours for the whole app. Zest (default), Catppuccin, Gruvbox, Nord and Solarized are built in, each with a dark and a light version picked by Theme. Your own themes are listed after them.

Both apply straight away, with no restart.

#### Custom themes

Put `.css` files in ZestBay's themes folder (`~/.config/zestbay/themes/`) and each one appears under **Preferences › Appearance › Palette**, named after the file. ZestBay checks the folder every second, so editing or regenerating a file restyles the running app straight away. **Open themes folder** in Preferences creates the folder if needed and opens it. Files over 256 KB are skipped.

Only CSS custom properties (`--name: value`) are read, and only colours: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()` and `var(--other)`. Selectors and other properties are ignored. Anything a theme leaves out keeps the Zest colour.

```css
:root {
  --accent: #cba6f7;
  --bg-canvas: #11111b;
  --sig-audio: #89b4fa;
}
@media (prefers-color-scheme: light) {
  :root { --bg-canvas: #dce0e8; }
}
```

`:root` applies to both modes. `@media (prefers-color-scheme: dark|light)`, `.dark`/`.light` and `[data-theme="dark|light"]` blocks apply to one mode, matching the **Theme** setting (System, Dark or Light).

ZestBay's colour names:

| Group | Variables |
|-------|-----------|
| Surfaces | `--bg-canvas` `--bg-panel` `--bg-surface` `--bg-menu` `--bg-raised` `--bg-inset` `--bg-hover` `--bg-subtle` |
| Borders | `--border-strong` `--border-hairline` `--border-panel` `--grid-dot` |
| Text | `--text-primary` `--text-strong` `--text-secondary` `--text-icon` `--text-muted` `--text-disabled` `--text-on-accent` `--text-destructive` |
| Accent | `--accent` `--accent-hover` |
| Wires and pins | `--sig-audio` `--sig-midi` `--sig-video` |
| Node kinds | `--cat-hardware` `--cat-virtual` `--cat-app` `--cat-plugin` `--cat-midi` `--cat-subgraph` |

#### Using your desktop's generated colours

A file doesn't need ZestBay's names. If it defines a pywal-style set (`--background`, `--foreground`, `--color0`…`--color15`) or a base16 set (`--base00`…`--base0F`), ZestBay builds the whole palette from it: surfaces and borders are shades between background and foreground, the accent is blue (`color4` / `base0D`), audio is cyan, MIDI magenta, and so on. Any ZestBay names in the same file override those choices.

- **pywal**: link the generated file, `ln -s ~/.cache/wal/colors.css ~/.config/zestbay/themes/wal.css`, then pick "wal". Every `wal` run restyles ZestBay.
- **wallust, stylix and other template tools**: add a template that writes a `.css` file into the themes folder with ZestBay's names, a pywal-style set or a base16 set.
- **matugen**: save this template as `~/.config/matugen/templates/zestbay.css`:

  ```css
  @media (prefers-color-scheme: dark) {
    :root {
      --background: {{colors.surface.dark.hex}};
      --foreground: {{colors.on_surface.dark.hex}};
      --color1: {{colors.error.dark.hex}};
      --color2: {{colors.secondary.dark.hex}};
      --color3: {{colors.tertiary.dark.hex}};
      --color4: {{colors.primary.dark.hex}};
      --color5: {{colors.tertiary.dark.hex}};
      --color6: {{colors.primary.dark.hex}};
    }
  }
  @media (prefers-color-scheme: light) {
    :root {
      --background: {{colors.surface.light.hex}};
      --foreground: {{colors.on_surface.light.hex}};
      --color1: {{colors.error.light.hex}};
      --color2: {{colors.secondary.light.hex}};
      --color3: {{colors.tertiary.light.hex}};
      --color4: {{colors.primary.light.hex}};
      --color5: {{colors.tertiary.light.hex}};
      --color6: {{colors.primary.light.hex}};
    }
  }
  ```

  and add it to `~/.config/matugen/config.toml`:

  ```toml
  [templates.zestbay]
  input_path = '~/.config/matugen/templates/zestbay.css'
  output_path = '~/.config/zestbay/themes/matugen.css'
  ```

  Run matugen once, pick "matugen" as the palette, and every later run restyles ZestBay while it is open.

### System Tray
- Start minimized (background service mode) and close to tray; `zestbay --hidden` (or `--daemon`) starts hidden for one run, `--show` forces the window open, `--no-tray` runs without a tray icon
- Left-click the tray icon to show or hide the window; scroll on it to change the [master volume](#volume-control) and middle-click to mute it
- Nodes marked for the tray get their own volume icon (see [Volume Control](#volume-control))
- Tray menu: Show/Hide ZestBay, Plugin UIs (open any plugin's UI), Add plugin…, Patchbay rules…, Rules enabled and Exclusive mode toggles, Preferences…, Quit

### Keyboard Shortcuts

Press **?** or **F1** (or use the **?** button at the canvas's bottom-right, or the menu) for this list inside ZestBay.

**Move around**

| Key | Action |
|-----|--------|
| Wheel | Zoom around the cursor, or pan when the Scroll switch is on Pan |
| Ctrl+wheel | Do the other one: pan in Zoom mode, zoom in Pan mode |
| Shift+wheel, tilt wheel, touchpad | Pan (touchpad scrolling pans in both modes; pinch zooms) |
| Middle-drag | Pan |
| Left-drag on empty canvas | Pan, or draw a selection box when Drag on empty canvas is Select |
| W | Switch Drag on empty canvas between Pan and Select |
| Space (hold) | Pan by moving the mouse, from anywhere and in any mode, even while dragging a node or a wire |
| Shift (hold, on empty canvas) | Drag does the other one: select instead of pan, or pan instead of select |
| Home | Fit the graph to the view |
| F | Frame the selected nodes (everything when nothing is selected) |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / zoom out / reset zoom |

**Select**

| Key | Action |
|-----|--------|
| Click | Select a node, a wire or a block line |
| Ctrl+Click | Add to or remove from the selection |
| Shift or Ctrl (while drawing a selection box) | Add to the selection |
| Ctrl+A | Select all nodes and wires (not block rules) |
| Escape | Cancel a drag or placement, clear the selection, then go up one level out of a subgraph |

**Connect and edit**

| Key | Action |
|-----|--------|
| Drag from a port | Connect to another port |
| Right-drag from a port | Block the pair (a red line) |
| Delete / Backspace | Disconnect the selected wires; remove the selected plugins, subgraphs and virtual devices (asks first); hide the other selected nodes; remove the selected block rules |
| Arrow keys | Move the selected nodes one grid step (1 px without snap to grid, 10 px with Shift) |
| Shift (while dragging a node) | Snap to nearby nodes (when snap to grid is off) |
| Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y) | Undo / redo node moves, Auto layout, connecting and disconnecting wires, dropping a plugin onto a wire, snapping and unsnapping meters, hiding nodes |
| Double-click | Open a subgraph |

**Layout and application**

| Key | Action |
|-----|--------|
| L | Auto layout (pinned nodes stay put) |
| Shift+L | Auto layout including pinned nodes |
| Ctrl+F | Search nodes and ports |
| Ctrl+S | Save every modified plugin's settings into its selected preset |
| F1 or ? | Show the shortcut list |
| Ctrl+Q | Quit |

### Persistence
Everything is saved to `~/.config/zestbay/` as JSON. Settings and libraries sit in that folder; each [session](#sessions) has its own folder under `sessions/<name>/` with everything that makes up a setup.

**Shared by every session** (`~/.config/zestbay/`):

| File | Contents |
|------|----------|
| `preferences.json` | All user settings, including OSC, theme, palette and wire style |
| `themes/` | Your [custom themes](#custom-themes), one `.css` file each |
| `window.json` | Window position and size |
| `presets.json`, `preset-files/` | Plugin presets (with port names) and the state files they hold |
| `subgraph_templates/` | Saved subgraph templates |
| `current_session` | The session that opens by default |

**Per session** (`~/.config/zestbay/sessions/<name>/`):

| File | Contents |
|------|----------|
| `plugins.json` | Active plugin instances (LV2, LADSPA, VST2, VST3, CLAP) with parameters, state and port names, including custom LSP Mixer input names |
| `plugin-state/` | State files plugins keep per instance |
| `links.json` | Connections of plugins, subgraphs and virtual devices |
| `rules.json`, `rule_backups/` | Patchbay connect and block rules, and their backups |
| `subgraphs.json` | Subgraphs: settings, member plugins, parent subgraph, view |
| `virtual_devices.json` | Virtual sinks and sources |
| `midi_mappings.json` | MIDI CC/note-to-parameter mappings |
| `volume.json` | Plugin parameters used as volumes, the master volume node, the nodes with a tray volume icon and each icon's style, colour and letter |
| `layout.json` | Node positions in the graph view |
| `pinned.json`, `hidden.json` | Pinned and hidden nodes |
| `docked-meters.json` | Meters snapped onto a port, and to which side |
| `default_node.txt` | The default node for unruled app streams |
| `viewport.json` | Pan and zoom state |
| `tempo.json` | The [plugin tempo](#plugin-tempo), time signature and whether it follows the PipeWire graph |
| `nsm.json` | Whether the window was shown, when a [session manager](#session-managers-raysession-nsm-agordejo) runs ZestBay |

Subgraph and virtual device files from older versions are upgraded when ZestBay starts (the original is kept as `<file>.pre-upgrade`); a config file that can't be read is kept as `<file>.corrupt-<date>` and reported.

## Installation

The [official website](https://zestworx.com/zestbay) has the same install steps with a short overview of the features.

### Ubuntu (PPA)

ZestBay is available from a Launchpad PPA for Ubuntu 24.04 LTS and 26.04 LTS
(and derivatives such as Linux Mint and Pop!_OS). Launchpad builds it against
each release's own libraries, so it installs cleanly on both.

```bash
sudo add-apt-repository ppa:lemonxah/tools
sudo apt update
sudo apt install zestbay
sudo apt install zestins    # optional: ZestBay's own LV2 plugins
```

Updates then arrive through the normal `apt upgrade`. To remove it:
`sudo apt remove zestbay && sudo add-apt-repository --remove ppa:lemonxah/tools`.

PPA page: <https://launchpad.net/~lemonxah/+archive/ubuntu/tools>

### Debian

Download the `.deb` for your release from the
[latest release](https://github.com/lemonxah/zestbay/releases/latest)
(`zestbay_<version>-debian12_amd64.deb` for Debian 12 "bookworm",
`zestbay_<version>-debian13_amd64.deb` for Debian 13 "trixie") and install it
with apt, which pulls in the dependencies:

```bash
sudo apt install ./zestbay_<version>-debian13_amd64.deb
sudo apt install ./zestins_<version>-debian13_amd64.deb   # optional: ZestBay's own LV2 plugins
```

The package is built per release, so use the one that matches your Debian
version. It doesn't update through `apt upgrade`; download the new one for
each release.

### AppImage (any distro)

Each release has `zestbay-<version>-x86_64.AppImage`, one file that runs
without installing anything:

```bash
chmod +x zestbay-<version>-x86_64.AppImage
./zestbay-<version>-x86_64.AppImage
```

It runs on distros with glibc 2.39 or newer (Ubuntu 24.04, Debian 13, current
Fedora and Arch Linux, and later). It brings its own Qt, lilv and the
Zestins, and uses your system's PipeWire, X11 and OpenGL libraries, and GTK3
when a plugin UI needs it, so plugin UIs load against the same GTK as the
plugins themselves. On a minimal
system without `libOpenGL.so.0`, install `libopengl0` (Debian/Ubuntu) or
`libglvnd-opengl` (Fedora). Plugins are found in the usual folders (see
[Plugin folders](#plugin-folders)). Each release
also has a `.zsync` file, so AppImage update tools can fetch only what
changed.

`pkg/appimage/build-appimage.sh` (`just appimage`) builds it in an Ubuntu
24.04 container.

### Other distributions

- **Arch Linux**: ZestBay is in the official Arch Linux `extra` repository:
  `sudo pacman -S zestbay`. It is no longer on the AUR; if you installed the
  AUR package before, the `extra` package replaces it. The `pkg/zestbay/` and
  `pkg/zestbay-git/` PKGBUILDs in this repo are only for building a tagged
  release or the latest commit yourself.
- **Fedora (Audinux)**: the [Audinux](https://copr.fedorainfracloud.org/coprs/ycollet/audinux/) COPR repository for audio software packages ZestBay for Fedora (x86_64 and aarch64): `sudo dnf copr enable ycollet/audinux` then `sudo dnf install zestbay`. It is maintained by its packager, so it can lag behind the latest release.
- **Fedora**: each release has `zestbay-<version>-1.fc<NN>.x86_64.rpm` and `zestins-<version>-1.fc<NN>.x86_64.rpm`, built for the current Fedora release: `sudo dnf install ./zestbay-*.rpm ./zestins-*.rpm`.
- **Zestins on Arch**: `zestins` on the AUR (e.g. `paru -S zestins`), or build `pkg/zestins/` (or `pkg/zestins-git/`) with `makepkg -si`.
- **Zestins on any distro**: each release has `zestins-<version>-x86_64-linux.tar.gz` with a prebuilt `zestins.lv2` bundle; copy it to `~/.lv2/` or `/usr/lib/lv2/`.
- **Fedora/RPM, Nix, and the Debian/PPA packaging**: in `pkg/rpm/`, `pkg/nix/` and `pkg/deb/` (the Debian source packaging the PPA builds from is in `pkg/deb/debian/`). `pkg/deb/build-zestins-deb.sh` and `pkg/rpm/build-zestins-rpm.sh` (`just zestins-deb`, `just zestins-rpm`) build the Zestins packages; the PPA builds both from the one source package.
- **From source**: see below; `just install` builds and installs to `/usr`.

**Flatpak is not supported and never will be.** Use one of the packages above or build from source.

## Building from source

### Dependencies

**Runtime:**
- PipeWire
- ALSA library (libasound)
- Qt6 (Base, Declarative)
- lilv, LV2
- libX11
- D-Bus
- GTK3 (optional, loaded only for LV2 plugin UIs built with GTK3)

**Build:**
- Rust (current stable toolchain, at least 1.88) and Cargo
- Clang (libclang) and a C/C++ compiler
- CMake
- pkg-config
- Development headers for the runtime libraries above. Qt must be Qt6: ZestBay does not build against Qt5

#### Debian / Ubuntu

```sh
# Build dependencies
sudo apt install build-essential pkg-config cmake clang libclang-dev \
    libpipewire-0.3-dev libasound2-dev qt6-base-dev qt6-base-private-dev \
    qt6-declarative-dev qt6-declarative-private-dev liblilv-dev lv2-dev \
    libdbus-1-dev libx11-dev

# QML modules ZestBay loads when it runs
sudo apt install qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-dialogs \
    qml6-module-qtquick-layouts qml6-module-qtquick-shapes \
    qml6-module-qtquick-templates qml6-module-qtquick-window \
    qml6-module-qtqml-models qml6-module-qtqml-workerscript
```

The `rustc` package on Debian 13 and Ubuntu 24.04 is older than ZestBay needs, so install Rust with [rustup](https://rustup.rs) there.

#### Fedora

```sh
sudo dnf install rust cargo clang cmake pkgconf-pkg-config pipewire-devel \
    alsa-lib-devel qt6-qtbase-devel qt6-qtdeclarative-devel lilv-devel lv2-devel \
    libX11-devel dbus-devel
```

#### Arch Linux

```sh
sudo pacman -S --needed base-devel rust clang cmake pipewire alsa-lib \
    qt6-base qt6-declarative lilv lv2 libx11 dbus
```

Leave out `rust` if you manage your toolchain with `rustup`.

### Build

```sh
cargo build --release
```

The binaries are at `target/release/zestbay`, `target/release/zestbay-plugin-host` and `target/release/zestbay-ui-bridge`.

If the build stops in `cxx-qt-lib` with missing `QtQml/...` or `QtQuickControls2/...` headers and `qt5` in the include paths, it picked up Qt5 because the Qt6 development packages are not installed. Install them (see above), then run `cargo clean` and build again.

### Tests

```sh
cargo test --workspace
```

The LADSPA tests compile a small plugin against the system `ladspa.h`, which is in `ladspa-sdk` (Debian/Ubuntu), `ladspa-devel` (Fedora) or `ladspa` (Arch Linux). It is only needed for the tests, not to build or run ZestBay.

The live tests start their own PipeWire, a real ZestBay and real plugin hosts in a throwaway folder, so they never touch the audio you are listening to:

```sh
just test-live       # every plugin format, crashes, stalled hosts, PipeWire restarts, MIDI, overload, gap-free audio
just soak 10         # ten minutes of random adds, removals, crashes, restarts, period and sample-rate changes
just soak 480 30     # the same overnight, with 15 to 30 plugins loaded at all times
just bench           # 48 and 96 kHz at 256, 128 and 64 frames with 5 to 30 plugins, in a chain and side by side
just bench-baseline  # keep the last bench as the one later runs are compared with
just test-plugins    # load every plugin installed on this machine, one after the other
just test-plugins reverb   # only the plugins whose name or URI contains that word
just preflight       # what a release must pass: cargo tests, QML tests, sanitizer tests, clippy, then the live tests
```

`just release` runs `just preflight` first and stops before it changes anything if a test fails or if there are uncommitted changes.

Audio is checked by two small test plugins. One plays a tone and a running sample count; the other listens and counts every gap, every lost, repeated or zeroed sample, every silent stretch and every cycle that arrived late. A test fails when those numbers move where they should not, so "no dropouts" is measured and not assumed.

- `just soak` monitors one tone path while it adds, removes, crashes, bypasses and reconnects other plugins, restarts PipeWire and ZestBay, sends a stream of MIDI controller changes, and switches the period and the sample rate. The second number is the most plugins it loads (8 by default); it keeps at least half that many loaded. Every 20 rounds it removes them, prints memory, open files and threads, and fails if they keep growing. It prints a `ZESTBAY_SOAK_SEED`; set it to replay the same run.
- `just bench` reports, for each combination, gaps, late cycles, xruns, CPU, memory and the time spent processing against the length of a period, then how long a plugin takes to start, to come back after a crash, and how long a session takes to restore. Results go to `target/debug/live-bench/latest.json`; once a baseline is kept, a run fails when a combination that was clean no longer is or its CPU use rises by more than about 30%. `ZESTBAY_BENCH_RATES`, `ZESTBAY_BENCH_PERIODS`, `ZESTBAY_BENCH_PLUGINS` and `ZESTBAY_BENCH_SECONDS` change the grid.
- `just test-plugins` loads each plugin, passes the tone through it, moves its first parameter, bypasses it and removes it, and lists the ones that failed with the reason. Results go to `target/debug/live-sweep/latest.json`. `ZESTBAY_SWEEP_LIMIT` stops after that many plugins.

They need `pipewire`, `pw-link`, `pw-dump`, `pw-metadata`, `pw-top`, `pw-midiplay` and `pw-mididump` on the `PATH`, and a C compiler with the LV2 headers for the test plugins. Formats whose test plugin is not installed are skipped and named in the output.

### Run

```sh
./target/release/zestbay
```

Or from the project root (for development, so the tray icon theme path resolves):

```sh
cargo run --release
```

Command-line options (`zestbay --help` lists them too; an unknown option prints an error and the usage):

| Option | Effect |
|--------|--------|
| `--session <name>`, `--profile <name>` | Open the named [session](#sessions) for this run (created if it doesn't exist) |
| `--session-path <folder>` | Use a folder as the session for this run (`--session_path` and `--option=value` also work) |
| `--config-dir <folder>` | Use another configuration folder instead of `~/.config/zestbay` (also `ZESTBAY_CONFIG_DIR`) |
| `--no-save`, `--read-only` | Run without saving settings, sessions, rules or layout changes |
| `--safe-mode` | Start without restoring saved plugins (they stay in `plugins.json`) |
| `--no-rules` | Start with the patchbay rules turned off for this run |
| `--hidden`, `--daemon` | Start with the window hidden in the tray |
| `--show` | Show the window at startup even if *Start minimized to tray* is on |
| `--no-tray` | No tray icon; closing the window quits |
| `--osc-port <port>` / `--no-osc` | Turn [OSC](#osc-remote-control) on at this port, or off, for this run |
| `--log-level <level>` | `off`, `error`, `warn`, `info`, `debug`, `trace`, or a `RUST_LOG`-style filter such as `zestbay=debug` |
| `-v` / `-q` | Log more (`-v` debug, `-vv` trace) or less (`-q` warn, `-qq` error, `-qqq` off) |
| `--lv2-path`, `--clap-path`, `--vst3-path`, `--vst2-path`, `--ladspa-path <folder>` | Extra [plugin folder](#plugin-folders) for this run; repeat it or give `a:b:c` |
| `--no-standard-plugin-paths` | Don't search the standard plugin folders for this run |
| `--list-sessions` | Print the saved sessions (`*` marks the one that opens by default) and exit |
| `--list-plugin-paths` | Print the folders searched for each plugin format and exit |
| `--completions <shell>` | Print a completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell` |
| `-- <Qt options>` | Everything after `--` is left for Qt, e.g. `zestbay -- -platform xcb` |

While ZestBay runs, control it from the terminal with [`zbctl`](#zbctl-command-line-control). Starting `zestbay` a second time shows the running window instead of opening another copy.

Options given on the command line apply to that run only and are never saved. `RUST_LOG=debug zestbay` also still works.

## Installing plugins

### Zestins: ZestBay's own LV2 plugins

Zestins are small, dependency-free LV2 plugins that come with ZestBay and also work in any other LV2 host: Utility (gain, balance, mute, polarity, mono), Meter, EQ, Gate, Compressor, Delay, Reverb, Push to Talk, Tone Generator, a simple Synth, MIDI Switch and MIDI Utility, each with an X11 UI. They are a separate package, `zestins`, so install it alongside ZestBay (see [Installation](#installation)), or build them from this repository:

```sh
make -C zestins            # build/zestins.lv2
make -C zestins install    # into ~/.lv2; ZestBay finds them on its next plugin scan
```

Details and the list of plugin URIs are in [`zestins/README.md`](zestins/README.md). (The [level meters](#level-meters) are different: they are built into ZestBay itself and need no package.)

ZestBay scans for LV2, LADSPA, VST2, VST3 and CLAP plugins when it starts; after adding
plugins, press **Rescan** in Add plugin (or restart).

For faster startup, saved plugins can restore without waiting for the full
plugin scan. Discovery runs in the background, with progress in the status bar. CLAP, VST2 and
VST3 libraries are scanned in up to four isolated processes at a time. Saved
plugins start directly from their stored descriptors and library paths; LV2
plugins use their saved URIs. Older configs and missing paths fall back to
discovery, then gain updated paths automatically for the next launch.

Plugins installed while ZestBay is running show up without a restart: **Add
plugin** has a **Rescan** button, and opening Add plugin rescans in the
background by itself when the last scan is more than 10 minutes old. Running
plugins are not touched by a rescan.

### Plugin folders

ZestBay sees every plugin installed on your system.

- **Plugins from your distro** (e.g. `pacman -S lsp-plugins x42-plugins`) go
  to the system folders and are found automatically.
- **Paid or custom plugins** (Pianoteq, commercial VST3s, your own builds): put
  the plugin bundle in your home folder, or install it system-wide with the
  vendor's installer.

| Format | Your plugins | System-wide |
|---|---|---|
| LV2 | `~/.lv2/` | `/usr/lib/lv2/`, `/usr/local/lib/lv2/` |
| LADSPA | `~/.ladspa/` | `/usr/lib/ladspa/`, `/usr/local/lib/ladspa/`, `/usr/lib64/ladspa/` |
| VST2 | `~/.vst/`, `~/.vst2/` | `/usr/lib/vst/`, `/usr/local/lib/vst/` (also `vst2` and `lib64` variants) |
| VST3 | `~/.vst3/` | `/usr/lib/vst3/`, `/usr/local/lib/vst3/`, `/usr/lib64/vst3/` |
| CLAP | `~/.clap/` | `/usr/lib/clap/`, `/usr/local/lib/clap/`, `/usr/lib64/clap/` |

**Your own folders** (for example one folder of plugins per DAW): open
**Preferences › Plugin folders** and add them per format with **Browse…** or
by typing the path. Each format also has a switch for its standard folders, so
ZestBay can search only the folders you list. Changes rescan the plugin list
right away and are kept in `preferences.json`.

For one run, add folders from the command line instead (they are not saved):

```sh
zestbay --clap-path ~/audio/bitwig/clap --vst3-path ~/audio/reaper/vst3:/opt/vst3
zestbay --lv2-path ~/my-lv2 --no-standard-plugin-paths   # only this folder
zestbay --list-plugin-paths                              # show what is searched
```

The usual environment variables also work: `LADSPA_PATH` (LADSPA),
`VST_PATH` (VST2), `VST3_PATH`, `CLAP_PATH` (colon-separated). Folders are
searched in this order: command line, Preferences, environment variable, then
the standard folders. `LV2_PATH` *replaces* the standard LV2 folders, so
include the defaults you still want:

```sh
LV2_PATH="$HOME/.lv2:/usr/lib/lv2:/opt/my-plugins/lv2" zestbay
```

### LADSPA compatibility

LADSPA `.so` libraries are scanned in isolated subprocesses. Every plugin in a
library is listed (many classic effects, such as SWH, TAP and CAPS, exist only
as LADSPA). Audio and control ports, port ranges (including sample-rate
scaled, logarithmic, integer and toggled controls), bypass and MIDI CC learn
are supported; control output ports are read back. LADSPA has no UI, MIDI or
state API, so a plugin's settings are saved as parameter values and its
controls appear in ZestBay's own parameter panel.

### VST2 compatibility

Native Linux VST2 `.so` plugins are scanned in isolated subprocesses. VST2
supports audio effects and instruments, normalized parameters, MIDI input and
MIDI learn, bypass, native X11 editors, shell plugins, and saved state (plugin
chunks or program/parameter fallback). Audio processing supports both VST 2.4
replacing callbacks and older accumulating callbacks.

Windows VST2 plugins need Wine and yabridge. Add the Windows plugin folder to
`yabridgectl`, run `yabridgectl sync`, then restart ZestBay:
its VST2 scanner finds the Linux wrappers in `~/.vst/yabridge`. Direct Windows
DLL loading and loading a different CPU architecture are not supported.
[Yabridge](https://github.com/robbert-vdh/yabridge) compatibility varies by
plugin and Wine version.

VST2 currently receives short MIDI messages; plugin-generated MIDI output,
SysEx, offline processing, and DAW tempo/transport synchronization are not
implemented. Scan subprocesses protect discovery, and like every other format
the plugin runs in its own `zestbay-plugin-host` process.

The backend declares the required C ABI locally and does not bundle Steinberg
SDK headers. This implementation detail does not resolve SDK licensing or
trademark obligations for distributors; see the
[Steinberg VST2 licensing FAQ](https://steinbergmedia.github.io/vst3_dev_portal/pages/FAQ/Licensing.html#specific-vst-2).

## Architecture

ZestBay uses a multi-threaded architecture with clean separation between components:

- The **Qt/QML thread** runs the UI and polls for events at a configurable interval
- The **PipeWire thread** owns the graph state, processes audio in RT callbacks, and handles all PipeWire API calls
- The **tray thread** runs the D-Bus StatusNotifier service independently
- The **plugin UI thread** manages native LV2 plugin UI windows that run inside ZestBay, and drives GTK3 only once a GTK3 UI has loaded it
- Each third-party plugin runs in its own **`zestbay-plugin-host` process** with its own PipeWire node, so a crashing plugin can't take ZestBay down; the **`zestbay-ui-bridge` process** hosts LV2 UIs that can run out of process
- **Subgraph edges** and **virtual devices** are PipeWire nodes ZestBay owns: pass-through filters and in-process loopback modules
- Communication uses typed channels (`mpsc`) and lock-free atomics -- no mutexes on the audio path

## Feedback

Found a bug or want a feature? Open an issue on [GitHub](https://github.com/lemonxah/zestbay/issues). **About ZestBay** (menu) has **Report an issue** and **Request a feature** buttons that open a new issue in your browser, with your version filled in for bug reports. Project page: [zestworx.com/zestbay](https://zestworx.com/zestbay).

## License

[MIT](LICENSE). The bundled IBM Plex fonts are under the [SIL Open Font License](fonts/OFL.txt).

### Name and logo

The license covers the code, not the ZestBay name, logo and app icon.

- Distributions may use them for packages built from the released source, with patches limited to packaging, building and security fixes.
- Modified versions and forks need their own name, logo and app ID, and may say they are based on ZestBay.
- Flatpak builds may not be published under the ZestBay name, logo or app ID. They are unofficial, and issues reported from them are closed.
