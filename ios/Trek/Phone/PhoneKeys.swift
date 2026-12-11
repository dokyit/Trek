import Foundation
import Security

/// The user's API keys for the providers this phone calls itself, one Keychain item each. By
/// default a key stays on this device: not synced to iCloud Keychain, not in backups. The user may
/// choose, per key, to sync it with iCloud Keychain to their other Apple devices (end-to-end
/// encrypted by Apple); it's never sent to a paired computer, to Trek, or into logs.
nonisolated enum PhoneKeys {
    static let service = "dev.trek.TrekMobile.provider-keys"
    /// Posted (on the main queue) after a key is saved or removed: the phone's agents change.
    static let changed = Notification.Name("PhoneKeysChanged")

    /// The key saved for `provider` (`anthropic`), or nil: this device's own or a synced one.
    static func key(_ provider: String) -> String? {
        var query = base(provider)
        query[kSecAttrSynchronizable as String] = kSecAttrSynchronizableAny
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        let key = String(decoding: data, as: UTF8.self)
        return key.isEmpty ? nil : key
    }

    static func has(_ provider: String) -> Bool { key(provider) != nil }

    /// Whether `provider`'s key syncs with iCloud Keychain.
    static func isSynced(_ provider: String) -> Bool {
        var query = base(provider)
        query[kSecAttrSynchronizable as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        return SecItemCopyMatching(query as CFDictionary, nil) == errSecSuccess
    }

    /// Saves `key` for `provider` (trimmed), replacing any; an empty one removes it. `synced` puts
    /// it in iCloud Keychain, else it stays on this device only. False when the Keychain didn't
    /// take it, or didn't let the old one go (that one stays).
    @discardableResult
    static func save(_ key: String, for provider: String, synced: Bool = false) -> Bool {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        var gone = base(provider)
        gone[kSecAttrSynchronizable as String] = kSecAttrSynchronizableAny
        let deleted = SecItemDelete(gone as CFDictionary)
        guard deleted == errSecSuccess || deleted == errSecItemNotFound else { return false }
        defer { DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: provider) } }
        guard !key.isEmpty else { return true }
        var item = base(provider)
        item[kSecValueData as String] = Data(key.utf8)
        item[kSecAttrSynchronizable as String] = synced
        // A synced item can't be "this device only"; both wait for the first unlock.
        item[kSecAttrAccessible as String] = synced ? kSecAttrAccessibleAfterFirstUnlock : kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    /// Moves `provider`'s key into or out of iCloud Keychain.
    @discardableResult
    static func setSynced(_ synced: Bool, for provider: String) -> Bool {
        guard let key = key(provider) else { return false }
        return save(key, for: provider, synced: synced)
    }

    /// False when the Keychain kept it.
    @discardableResult
    static func remove(_ provider: String) -> Bool { save("", for: provider) }

    private static func base(_ provider: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: provider]
    }
}
