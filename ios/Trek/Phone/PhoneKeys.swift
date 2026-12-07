import Foundation
import Security

/// The user's API keys for the providers this phone calls itself, one Keychain item each. They stay
/// on this device: not synced to iCloud Keychain, not in backups, never sent to a paired machine.
nonisolated enum PhoneKeys {
    static let service = "dev.trek.TrekMobile.provider-keys"
    /// Posted (on the main queue) after a key is saved or removed: the phone's agents change.
    static let changed = Notification.Name("PhoneKeysChanged")

    /// The key saved for `provider` (`anthropic`), or nil.
    static func key(_ provider: String) -> String? {
        var query = base(provider)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        let key = String(decoding: data, as: UTF8.self)
        return key.isEmpty ? nil : key
    }

    static func has(_ provider: String) -> Bool { key(provider) != nil }

    /// Saves `key` for `provider` (trimmed), replacing any; an empty one removes it.
    @discardableResult
    static func save(_ key: String, for provider: String) -> Bool {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        SecItemDelete(base(provider) as CFDictionary)
        defer { DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: provider) } }
        guard !key.isEmpty else { return true }
        var item = base(provider)
        item[kSecValueData as String] = Data(key.utf8)
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    static func remove(_ provider: String) { save("", for: provider) }

    private static func base(_ provider: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: provider,
         kSecAttrSynchronizable as String: false]
    }
}
