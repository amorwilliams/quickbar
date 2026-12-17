import AppKit
import Carbon
import QuickbarKit

final class HotKeyManager {
    var onPanel: (() -> Void)?
    var onCreator: (() -> Void)?

    private var panelRef: EventHotKeyRef?
    private var creatorRef: EventHotKeyRef?
    private var handlerRef: EventHandlerRef?
    private var panelID = EventHotKeyID(signature: OSType(0x5142_504E), id: 1) // 'QBPN'
    private var creatorID = EventHotKeyID(signature: OSType(0x5142_4352), id: 2) // 'QBCR'
    private var panelAccelerator: String?
    private var creatorAccelerator: String?

    init() {
        installHandler()
    }

    deinit {
        unregisterAll()
        if let handlerRef {
            RemoveEventHandler(handlerRef)
        }
    }

    func currentPanelAccelerator() -> String? { panelAccelerator }
    func currentCreatorAccelerator() -> String? { creatorAccelerator }

    func apply(panel: String?, creator: String?) {
        unregisterAll()
        panelAccelerator = panel
        creatorAccelerator = creator
        if let panel {
            do {
                let accel = try Accelerator.parse(panel)
                var ref: EventHotKeyRef?
                let status = RegisterEventHotKey(
                    accel.keyCode,
                    accel.carbonModifiers,
                    panelID,
                    GetEventDispatcherTarget(),
                    0,
                    &ref
                )
                if status == noErr {
                    panelRef = ref
                }
            } catch {
            }
        }
        if let creator {
            do {
                let accel = try Accelerator.parse(creator)
                var ref: EventHotKeyRef?
                let status = RegisterEventHotKey(
                    accel.keyCode,
                    accel.carbonModifiers,
                    creatorID,
                    GetEventDispatcherTarget(),
                    0,
                    &ref
                )
                if status == noErr {
                    creatorRef = ref
                }
            } catch {
            }
        }
    }

    func unregisterAll() {
        if let panelRef {
            UnregisterEventHotKey(panelRef)
            self.panelRef = nil
        }
        if let creatorRef {
            UnregisterEventHotKey(creatorRef)
            self.creatorRef = nil
        }
    }

    private func installHandler() {
        var eventType = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        let userData = Unmanaged.passUnretained(self).toOpaque()
        InstallEventHandler(
            GetEventDispatcherTarget(),
            { (_, event, userData) -> OSStatus in
                guard let userData else { return OSStatus(eventNotHandledErr) }
                let manager = Unmanaged<HotKeyManager>.fromOpaque(userData).takeUnretainedValue()
                var hotKeyID = EventHotKeyID()
                GetEventParameter(
                    event,
                    EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID),
                    nil,
                    MemoryLayout<EventHotKeyID>.size,
                    nil,
                    &hotKeyID
                )
                DispatchQueue.main.async {
                    if hotKeyID.id == manager.panelID.id {
                        manager.onPanel?()
                    } else if hotKeyID.id == manager.creatorID.id {
                        manager.onCreator?()
                    }
                }
                return noErr
            },
            1,
            &eventType,
            userData,
            &handlerRef
        )
    }
}
