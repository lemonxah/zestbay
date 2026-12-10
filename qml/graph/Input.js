function updateHover(graph, sx, sy) {
    var port = -1;
    var link = -1;
    var btn = "";
    var empty = false;
    var blockUnder = null;
    var nodeUnder = -1;
    if (sx >= 0 && graph.connectFromPortId < 0 && graph.dragNodeId < 0 && !graph.groupDragging) {
        port = graph.findPortAt(sx, sy);
        nodeUnder = graph.findNodeAt(sx, sy);
        if (nodeUnder < 0 && port >= 0 && graph.portPositions[port])
            nodeUnder = graph.portPositions[port].nodeId;
        if (port < 0) {
            var hit = graph.findButtonAt(sx, sy);
            if (hit) {
                btn = hit.nodeId + ":" + hit.button;
            } else if (nodeUnder < 0) {
                var wire = graph.wireAt(sx, sy);
                link = wire.link;
                blockUnder = wire.block;
                empty = link < 0 && !blockUnder;
            }
        }
    }
    var blockKeyUnder = blockUnder ? graph.blockKey(blockUnder) : "";
    var nodeChanged = nodeUnder !== graph.hoveredNodeId;
    var changed = nodeChanged || blockKeyUnder !== graph.hoveredBlockKey || port !== graph.hoveredPortId || link !== graph.hoveredLinkId || btn !== graph.hoveredButton;
    graph.hoveredBlockKey = blockKeyUnder;
    graph.hoveredPortId = port;
    graph.hoveredLinkId = link;
    graph.hoveredButton = btn;
    graph.hoveredNodeId = nodeUnder;
    graph.hoverEmpty = empty;
    graph.updateCursor();
    if (nodeChanged || port >= 0 || btn !== "") {
        graph.hideNameTip();
        if (nodeUnder >= 0 && port < 0 && btn === "" && graph.nameTruncated[nodeUnder])
            graph.elements.nameTimer.restart();
    }
    if (changed) {
        if (port >= 0 && graph.portPositions[port]) {
            var pp = graph.portPositions[port];
            var sp = graph.toScreen(pp.cx, pp.cy);
            graph.elements.pinTip.text = graph.portName(port);
            graph.elements.pinTip.x = sp.x + 10;
            graph.elements.pinTip.y = sp.y + 10;
            graph.elements.pinTip.open();
        } else if (btn.indexOf(":pin") > 0) {
            var pn = graph.findNodeData(parseInt(btn));
            var pnPos = pn ? graph.nodePositions[pn.id] : null;
            if (pnPos) {
                var pinned = !!(pn.layoutKey && graph.pinnedNodes[pn.layoutKey]);
                var r = graph.pinRect(pn, pnPos.x, pnPos.y);
                var tp = graph.toScreen(r.x + r.w, r.y + r.h);
                graph.elements.pinTip.text = pinned ? "Pinned \u2014 click to unpin" : "Pin (keep this position)";
                graph.elements.pinTip.x = tp.x;
                graph.elements.pinTip.y = tp.y + 4;
                graph.elements.pinTip.open();
            }
        } else if (btn.indexOf(":ports") > 0) {
            var fnode = graph.findNodeData(parseInt(btn));
            var fPos = fnode ? graph.nodePositions[fnode.id] : null;
            if (fPos) {
                var fr = graph.portsRect(fnode, fPos.x, fPos.y);
                var ftp = graph.toScreen(fr.x + fr.w, fr.y + fr.h);
                graph.elements.pinTip.text = graph.isConnectedOnly(fnode) ? "Showing connected ports only — click to show all" : "Show connected ports only";
                graph.elements.pinTip.x = ftp.x;
                graph.elements.pinTip.y = ftp.y + 4;
                graph.elements.pinTip.open();
            }
        } else if (blockUnder) {
            graph.elements.pinTip.text = "Do not connect: " + blockUnder.label + ". Click to select; Delete removes the rule.";
            graph.elements.pinTip.x = sx + 12;
            graph.elements.pinTip.y = sy + 16;
            graph.elements.pinTip.open();
        } else {
            graph.elements.pinTip.close();
        }
        graph.elements.canvas.requestPaint();
    }
}

function updateCursor(graph) {
    var shape = Qt.ArrowCursor;
    if (graph.grabPanning || graph.spacePanning || graph.middlePanning)
        shape = Qt.ClosedHandCursor;
    else if (graph.spaceHeld)
        shape = Qt.OpenHandCursor;
    else if (graph.hoveredButton !== "" || graph.hoveredPortId >= 0)
        shape = Qt.PointingHandCursor;
    else if (graph.overrideState === "select" && graph.hoverEmpty)
        shape = Qt.CrossCursor;
    else if (graph.hoverEmpty && graph.placingNodeId < 0 && (graph.overrideState === "pan" || graph.dragAction === "pan"))
        shape = Qt.OpenHandCursor;
    if (graph.elements.mouseArea.cursorShape !== shape)
        graph.elements.mouseArea.cursorShape = shape;
}

function portName(graph, portId) {
    for (var nid in graph.portsByNode) {
        var ports = graph.portsByNode[nid];
        for (var i = 0; i < ports.length; i++) {
            if (ports[i].id === portId)
                return ports[i].name;
        }
    }
    return "";
}

function hideNameTip(graph) {
    graph.elements.nameTimer.stop();
    graph.elements.nameTip.close();
}

function showNameTip(graph) {
    var n = graph.hoveredNodeId >= 0 ? graph.findNodeData(graph.hoveredNodeId) : null;
    var pos = n ? graph.nodePositions[n.id] : null;
    if (!n || !pos || !graph.nameTruncated[n.id] || graph.hoveredPortId >= 0 || graph.hoveredButton !== "" || graph.dragNodeId >= 0 || graph.groupDragging || graph.grabPanning || graph.spacePanning || graph.middlePanning)
        return;
    graph.elements.nameTip.text = graph.nodeTitle(n);
    graph.elements.nameTip.width = Math.min(graph.elements.nameMetrics.advanceWidth + graph.elements.nameTip.leftPadding + graph.elements.nameTip.rightPadding + 2, Math.min(420, graph.width - 16));
    graph.placeNameTip(n, pos);
    graph.elements.nameTip.open();
    Qt.callLater(graph.placeNameTip, n, pos);
}

function placeNameTip(graph, n, pos) {
    var s = graph.toScreen(pos.x, pos.y);
    graph.elements.nameTip.x = Math.max(8, Math.min(graph.width - graph.elements.nameTip.width - 8, s.x));
    var above = s.y - graph.elements.nameTip.height - 6;
    graph.elements.nameTip.y = above >= 8 ? above : s.y + graph.theme.nodeHeader * graph.zoom + 4;
}

function canTakeFocus(graph) {
    if (graph.activeFocus || !graph.hostWindow || !graph.hostWindow.active)
        return false;
    for (var item = graph.hostWindow.activeFocusItem; item; item = item.parent) {
        if (typeof item.cursorPosition === "number" && item.readOnly !== true)
            return false;
        var kind = String(item);
        if (kind.indexOf("QQuickPopupItem") === 0 || kind.indexOf("QQuickOverlay") === 0)
            return false;
    }
    return true;
}

function takeFocusFromPointer(graph) {
    if (canTakeFocus(graph))
        graph.forceActiveFocus();
}

function keyShortcutOverride(graph, event) {
    if (event.key === Qt.Key_Escape && (graph.placingNodeId >= 0 || graph.connectFromPortId >= 0 || graph.hasSelection() || graph.currentSubgraph !== ""))
        event.accepted = true;
}

function keyPressed(graph, event) {
    var ctrl = !!(event.modifiers & Qt.ControlModifier);
    var shift = !!(event.modifiers & Qt.ShiftModifier);
    var plain = !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier));

    if (event.key === Qt.Key_Shift) {
        graph.shiftHeld = true;
        return;
    }
    if (event.key === Qt.Key_Space && plain) {
        if (!event.isAutoRepeat && !graph.spaceHeld) {
            graph.spaceHeld = true;
            graph.spacePanning = false;
            graph.hideNameTip();
            graph.updateCursor();
        }
        event.accepted = true;
        return;
    }

    if (event.key === Qt.Key_Delete || event.key === Qt.Key_Backspace) {
        graph.deleteSelection();
        event.accepted = true;
    } else if (event.key === Qt.Key_Home) {
        graph.fitToView();
        event.accepted = true;
    } else if (event.key === Qt.Key_F && plain && !event.isAutoRepeat) {
        graph.frameSelection();
        event.accepted = true;
    } else if (event.key === Qt.Key_W && plain && !shift && !event.isAutoRepeat) {
        var nextAction = graph.dragAction === "select" ? "pan" : "select";
        graph.controller.set_preference("drag_action", nextAction);
        graph.dragAction = nextAction;
        graph.showToast(nextAction === "select" ? "Dragging on empty canvas now selects. Hold Shift or Space to pan." : "Dragging on empty canvas now pans. Hold Shift to select.");
        event.accepted = true;
    } else if ((event.key === Qt.Key_Question || (event.key === Qt.Key_Slash && shift)) && !ctrl) {
        graph.showShortcuts();
        event.accepted = true;
    } else if (event.key === Qt.Key_L && !event.isAutoRepeat && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))) {
        graph.requestAutoLayout(shift);
        event.accepted = true;
    } else if (ctrl && event.key === Qt.Key_A) {
        graph.selectAll();
        event.accepted = true;
    } else if (ctrl && event.key === Qt.Key_Z) {
        if (shift)
            graph.redo();
        else
            graph.undo();
        event.accepted = true;
    } else if (ctrl && event.key === Qt.Key_Y) {
        graph.redo();
        event.accepted = true;
    } else if (ctrl && (event.key === Qt.Key_Plus || event.key === Qt.Key_Equal)) {
        graph.zoomAt(graph.width / 2, graph.height / 2, graph.zoom * 1.1);
        event.accepted = true;
    } else if (ctrl && event.key === Qt.Key_Minus) {
        graph.zoomAt(graph.width / 2, graph.height / 2, graph.zoom / 1.1);
        event.accepted = true;
    } else if (ctrl && event.key === Qt.Key_0) {
        graph.zoomAt(graph.width / 2, graph.height / 2, 1.0);
        event.accepted = true;
    } else if (!ctrl && (event.key === Qt.Key_Left || event.key === Qt.Key_Right || event.key === Qt.Key_Up || event.key === Qt.Key_Down)) {
        var ndx = event.key === Qt.Key_Left ? -1 : event.key === Qt.Key_Right ? 1 : 0;
        var ndy = event.key === Qt.Key_Up ? -1 : event.key === Qt.Key_Down ? 1 : 0;
        if (graph.nudgeSelection(ndx, ndy, shift))
            event.accepted = true;
    } else if (event.key === Qt.Key_Escape) {
        if (graph.placingNodeId >= 0) {
            graph.finishPlacing();
        } else if (graph.connectFromPortId >= 0) {
            graph.connectFromPortId = -1;
            graph.connectFromDir = "";
            graph.connectAllCount = 0;
            graph.connectAllPairs = [];
            graph.connectBlocking = false;
            graph.connectHoverPortId = -1;
            graph.connectTargetBlocked = false;
            graph.elements.canvas.requestPaint();
        } else if (graph.hasSelection()) {
            graph.clearSelection();
        } else if (graph.currentSubgraph !== "") {
            graph.exitSubgraph();
        }
        event.accepted = true;
    }
}

function keyReleased(graph, event) {
    if (event.key === Qt.Key_Shift) {
        graph.shiftHeld = false;
    } else if (event.key === Qt.Key_Space && !event.isAutoRepeat) {
        graph.spaceHeld = false;
        graph.spacePanning = false;
        graph.updateCursor();
        event.accepted = true;
    }
}

function pointerDoubleClicked(graph, mouse) {
        if (mouse.button !== Qt.LeftButton)
            return;
        var volHit = graph.findButtonAt(mouse.x, mouse.y);
        if (volHit && volHit.button === "volume") {
            graph.setVolume(volHit.nodeId, 1, true, "pw");
            return;
        }
        if (volHit && (volHit.button === "hwvolume" || volHit.button === "hwmute" || volHit.button === "mute"))
            return;
        var dn = graph.findNodeData(graph.findNodeAt(mouse.x, mouse.y));
        if (dn && dn.type === "Subgraph")
            graph.enterSubgraph(dn.subgraphId);
    }

function pointerPressed(graph, mouse) {
    graph.forceActiveFocus();
    graph.elements.mouseArea.lastX = mouse.x;
    graph.elements.mouseArea.lastY = mouse.y;
    graph.elements.mouseArea.pressX = mouse.x;
    graph.elements.mouseArea.pressY = mouse.y;
    graph.hideNameTip();
    graph.grabPanning = false;
    graph.spacePanning = false;
    graph.shiftHeld = !!(mouse.modifiers & Qt.ShiftModifier);

    if (graph.placingNodeId >= 0) {
        graph.finishPlacing();
        return;
    }

    if (mouse.button === Qt.MiddleButton) {
        graph.middlePanning = true;
        graph.updateCursor();
        return;
    }

    if (mouse.button === Qt.RightButton) {
        rightPressed(graph, mouse);
        return;
    }

    if (mouse.button === Qt.LeftButton)
        leftPressed(graph, mouse);
}

function rightPressed(graph, mouse) {
    var blockPort = graph.findPortAt(mouse.x, mouse.y);
    if (blockPort >= 0) {
        Gestures.startBlockDrag(graph, blockPort, mouse);
        return;
    }
    var labelPort = graph.findPortLabelAt(mouse.x, mouse.y);
    if (labelPort >= 0) {
        graph.openPortMenu(labelPort);
        return;
    }
    var nodeId = graph.findNodeAt(mouse.x, mouse.y);
    var menuLinkId = nodeId < 0 ? graph.findLinkAt(mouse.x, mouse.y) : -1;
    if (menuLinkId >= 0) {
        Gestures.openLinkMenu(graph, menuLinkId);
    } else if (nodeId < 0 && graph.findBlockAt(mouse.x, mouse.y)) {
        Gestures.openBlockMenu(graph, mouse);
    } else if (nodeId >= 0) {
        Gestures.openNodeMenu(graph, nodeId);
    } else {
        Gestures.openCanvasMenu(graph, mouse);
    }
}

function leftPressed(graph, mouse) {
    if (graph.spaceHeld) {
        graph.spacePanning = true;
        graph.updateCursor();
        return;
    }

    var btnHit = graph.findButtonAt(mouse.x, mouse.y);
    if (btnHit) {
        Gestures.pressNodeButton(graph, btnHit, mouse);
        return;
    }

    var portId = graph.findPortAt(mouse.x, mouse.y);
    if (portId >= 0) {
        Gestures.startConnectDrag(graph, portId, mouse);
        return;
    }

    var nodeIdDrag = graph.findNodeAt(mouse.x, mouse.y);
    if (nodeIdDrag >= 0) {
        Gestures.pressNode(graph, nodeIdDrag, mouse);
        return;
    }

    var clickedWire = graph.wireAt(mouse.x, mouse.y);
    var clickedLinkId = clickedWire.link;
    var ctrlHeldWire = !!(mouse.modifiers & Qt.ControlModifier);
    if (clickedWire.block) {
        Gestures.pressBlock(graph, clickedWire.block, ctrlHeldWire);
        return;
    }
    if (clickedLinkId >= 0) {
        Gestures.pressLink(graph, clickedLinkId, ctrlHeldWire);
        return;
    }

    Gestures.pressEmptyCanvas(graph, mouse);
}

function pointerPositionChanged(graph, mouse) {
    if (mouse.buttons === Qt.NoButton)
        takeFocusFromPointer(graph);
    graph.shiftHeld = !!(mouse.modifiers & Qt.ShiftModifier);
    if (graph.volumeDragNodeId >= 0) {
        Gestures.dragVolume(graph, mouse);
        return;
    }
    if (graph.placingNodeId >= 0) {
        Gestures.movePlacingNode(graph, mouse);
        return;
    }

    if (graph.spaceHeld && graph.connectFromPortId < 0 && !graph.selectDragging) {
        Gestures.panWithSpace(graph, mouse);
        return;
    }

    if ((mouse.buttons & Qt.MiddleButton) || (graph.grabPanning && (mouse.buttons & Qt.LeftButton))) {
        Gestures.panWithGrab(graph, mouse);
        return;
    }

    if (graph.groupDragging && (mouse.buttons & Qt.LeftButton)) {
        Gestures.dragGroup(graph, mouse);
        return;
    }

    if (graph.dragNodeId >= 0 && (mouse.buttons & Qt.LeftButton)) {
        Gestures.dragNode(graph, mouse);
        return;
    }

    if (graph.connectFromPortId >= 0) {
        Gestures.dragConnection(graph, mouse);
        return;
    }

    if (graph.selectDragging) {
        Gestures.dragRubberBand(graph, mouse);
        return;
    }

    if (mouse.buttons === Qt.NoButton)
        graph.updateHover(mouse.x, mouse.y);
}

function pointerReleased(graph, mouse) {
    graph.activeSnapLines = [];
    if (graph.volumeDragNodeId >= 0 && mouse.button === Qt.LeftButton) {
        Gestures.finishVolumeDrag(graph, mouse);
        return;
    }
    if (mouse.button === Qt.MiddleButton) {
        graph.middlePanning = false;
        graph.updateCursor();
    }
    if (mouse.button === Qt.RightButton && graph.connectBlocking) {
        Gestures.finishBlockDrag(graph, mouse);
        return;
    }
    if (mouse.button === Qt.LeftButton)
        leftReleased(graph, mouse);
}

function leftReleased(graph, mouse) {
    if (graph.grabPanning) {
        graph.grabPanning = false;
        if (!graph.grabMoved)
            graph.clearSelection();
        graph.updateCursor();
    }
    if (graph.spacePanning) {
        graph.spacePanning = false;
        graph.updateCursor();
    }

    if (graph.connectFromPortId >= 0 && (mouse.modifiers & Qt.ShiftModifier) && graph.connectAllCount > 1) {
        Gestures.finishConnectAll(graph, mouse);
    } else if (graph.connectFromPortId >= 0) {
        Gestures.finishConnect(graph, mouse);
    }

    if (graph.groupDragging) {
        Gestures.finishGroupDrag(graph);
    }

    if (graph.dragNodeId >= 0 && graph.snapPreview && graph.snapPreview.meterId === graph.dragNodeId) {
        Gestures.dropMeterOnSnap(graph);
    } else if (graph.dragNodeId >= 0) {
        Gestures.dropNode(graph);
    }
    graph.dragNodeId = -1;
    graph.dragStartPos = null;
    graph.snapPreview = null;

    if (graph.selectDragging) {
        Gestures.finishRubberBand(graph);
    }
}

function pointerWheel(graph, wheel) {
        takeFocusFromPointer(graph);
        var ctrl = !!(wheel.modifiers & Qt.ControlModifier);
        var shift = !!(wheel.modifiers & Qt.ShiftModifier);
        var now = Date.now();
        var mods = (ctrl ? 1 : 0) | (shift ? 2 : 0);
        var burst = graph.wheelBurst;
        var continuing = !!burst && burst.mods === mods && now - burst.t < 250;
        if (!continuing) {
            burst = {
                mods: mods,
                kind: "",
                nodeId: -1,
                volumeKind: "",
                rest: 0
            };
            var wheelHit = graph.findButtonAt(wheel.x, wheel.y);
            if (wheelHit && wheelHit.kind && wheel.angleDelta.y !== 0) {
                burst.kind = "volume";
                burst.nodeId = wheelHit.nodeId;
                burst.volumeKind = wheelHit.kind;
            } else {
                var panByDefault = graph.wheelMode === "pan" || wheelFromTouchpad(wheel);
                burst.kind = shift || (panByDefault ? !ctrl : ctrl) ? "pan" : "zoom";
            }
        }
        burst.t = now;
        graph.wheelBurst = burst;
        if (burst.kind === "volume") {
            wheelVolume(graph, burst, wheel.angleDelta.y);
            return;
        }
        var sideways = wheel.angleDelta.y === 0 && wheel.pixelDelta.y === 0;
        if (burst.kind === "pan" || sideways) {
            graph.panByWheel(wheel);
            return;
        }
        if (wheel.angleDelta.y === 0)
            return;
        graph.zoomAt(wheel.x, wheel.y, graph.zoom * Math.pow(1.1, wheel.angleDelta.y / 120));
    }

function wheelVolume(graph, burst, delta) {
        var wn = graph.findNodeData(burst.nodeId);
        if (!wn || delta === 0)
            return;
        if (burst.rest !== 0 && (burst.rest > 0) !== (delta > 0))
            burst.rest = 0;
        burst.rest += delta;
        var notches = burst.rest > 0 ? Math.floor(burst.rest / 120) : Math.ceil(burst.rest / 120);
        if (notches === 0)
            return;
        burst.rest -= notches * 120;
        graph.setVolume(wn.id, graph.stepVolumeLevel(wn, burst.volumeKind, graph.nodeVolume(wn, burst.volumeKind), notches), true, burst.volumeKind);
}

function wheelFromTouchpad(wheel) {
        if (wheel.phase !== Qt.NoScrollPhase)
            return true;
        if (Qt.platform.pluginName === "xcb")
            return !!wheel.device && wheel.device.type === PointerDevice.TouchPad;
        return false;
}

function panByWheel(graph, wheel) {
        var step = Qt.styleHints.wheelScrollLines * 20;
        var dx = wheel.pixelDelta.x !== 0 ? wheel.pixelDelta.x : wheel.angleDelta.x / 120 * step;
        var dy = wheel.pixelDelta.y !== 0 ? wheel.pixelDelta.y : wheel.angleDelta.y / 120 * step;
        if (wheel.modifiers & Qt.ShiftModifier) {
            dx = dx !== 0 ? dx : dy;
            dy = 0;
        }
        if (dx === 0 && dy === 0)
            return;
        graph.hideNameTip();
        graph.panX += dx;
        graph.panY += dy;
        graph.clampPan();
        graph.elements.canvas.requestPaint();
    }
