import Foundation
import Security

/// Where the app leaves the notification extension what it needs to ask for a preview.
protocol WakeStoring {
    func load() -> WakeAccess?
    /// False if the keychain did not take it.
    func save(_ access: WakeAccess) -> Bool
    func clear()
}

/// The `WakeAccess` in the keychain the app shares with its extension: readable
/// after the first unlock, also while the iPhone is locked, and only on this
/// device. It outlives the app, so a start without an account clears it.
struct WakeStore: WakeStoring {
    // No access group named: the only one in the entitlements is the shared one.
    private static let item: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "de.zeibig.zerogrid.trail.wake",
        kSecAttrAccount: "access",
    ]

    func load() -> WakeAccess? {
        var query = Self.item
        query[kSecReturnData] = true
        query[kSecMatchLimit] = kSecMatchLimitOne
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data
        else { return nil }
        return try? JSONDecoder().decode(WakeAccess.self, from: data)
    }

    func save(_ access: WakeAccess) -> Bool {
        guard let data = try? JSONEncoder().encode(access) else { return false }
        clear()
        var item = Self.item
        item[kSecValueData] = data
        item[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    func clear() {
        SecItemDelete(Self.item as CFDictionary)
    }
}
