import Foundation
import Security

/// The server address in the keychain both targets share, readable while the iPhone is locked
/// (after the first unlock). The same place would later hold the key of the account.
enum AddressStore {
    // No access group named: the only one in the entitlements is the shared one.
    private static let item: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "weckruf-versuch",
        kSecAttrAccount: "server",
    ]

    static func save(_ address: String) -> OSStatus {
        SecItemDelete(item as CFDictionary)
        var new = item
        new[kSecValueData] = Data(address.utf8)
        new[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(new as CFDictionary, nil)
    }

    static func load() -> (address: String?, status: OSStatus) {
        var query = item
        query[kSecReturnData] = true
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        return ((found as? Data).flatMap { String(data: $0, encoding: .utf8) }, status)
    }
}
