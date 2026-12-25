import Foundation
import Security

/// The user's API keys for the providers this phone calls itself, one Keychain item each, under the
/// provider's id, or `<id>#<slot>` for a further account of it (`AccountKey`). By
/// default a key stays on this device: not synced to iCloud Keychain, not in backups. The user may
/// choose, per key, to sync it with iCloud Keychain to their other Apple devices (end-to-end
/// encrypted by Apple); it's never sent to a paired computer, to Trek, or into logs.
nonisolated enum PhoneKeys {
    static let service = "dev.trek.TrekMobile.provider-keys"
    /// Posted (on the main queue) after a key is saved or removed: the phone's agents change.
    static let changed = Notification.Name("PhoneKeysChanged")

    /// The key saved for `provider` (`anthropic`), or nil: this device's own, else a synced one.
    static func key(_ provider: String) -> String? {
        read(provider, synced: false) ?? syncedItem(provider).flatMap { read($0, synced: true) }
    }

    // MARK: Two keys of one name

    /// A name from before accounts had names of their own can stand for two keys: this device's
    /// and one another device syncs. Once both have been seen, the synced one is an account of
    /// its own here, under the name with this after it; both stay in the Keychain where they are.
    static let theirs = "#icloud"
    private static let partedKey = "phone.keys.parted"

    private static func parted() -> [String] { UserDefaults.standard.stringArray(forKey: partedKey) ?? [] }

    /// The Keychain's name for `name`'s synced key; nil where the one there is another account's.
    private static func syncedItem(_ name: String) -> String? {
        if name.hasSuffix(theirs) { return String(name.dropLast(theirs.count)) }
        return parted().contains(name) ? nil : name
    }

    /// From now on a key synced under `name` is another account than `name`. Nothing when there's
    /// none.
    static func keepApart(_ name: String) {
        guard !name.hasSuffix(theirs), there(name, synced: true), !parted().contains(name) else { return }
        UserDefaults.standard.set(parted() + [name], forKey: partedKey)
    }

    /// Whether `name`'s key can go into iCloud Keychain: not where another device's has its place.
    static func canSync(_ name: String) -> Bool { syncedItem(name) != nil || !there(name, synced: true) }

    private static func read(_ provider: String, synced: Bool) -> String? {
        var query = base(provider)
        query[kSecAttrSynchronizable as String] = synced
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        let key = String(decoding: data, as: UTF8.self)
        return key.isEmpty ? nil : key
    }

    static func has(_ provider: String) -> Bool { key(provider) != nil }

    /// The names with a key saved, this device's own and synced ones.
    static func names() -> Set<String> {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrSynchronizable as String: kSecAttrSynchronizableAny,
            kSecReturnAttributes as String: true,
            kSecMatchLimit as String: kSecMatchLimitAll,
        ]
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let items = out as? [[String: Any]] else { return [] }
        let own = items.filter { $0[kSecAttrSynchronizable as String] as? Bool != true }.compactMap { $0[kSecAttrAccount as String] as? String }
        let synced = items.filter { $0[kSecAttrSynchronizable as String] as? Bool == true }.compactMap { $0[kSecAttrAccount as String] as? String }
        for name in Set(own).intersection(synced) { keepApart(name) }
        let apart = parted()
        return Set(own + synced.map { apart.contains($0) ? $0 + theirs : $0 })
    }

    /// Puts a renewed token in the place of the one saved under `name`, telling nobody: it's the
    /// same account. What's there stays until the new one is in.
    @discardableResult
    static func renew(_ key: String, for name: String) -> Bool {
        var query = base(name)
        query[kSecAttrSynchronizable as String] = false
        let updated = SecItemUpdate(query as CFDictionary, [kSecValueData as String: Data(key.utf8)] as CFDictionary)
        guard updated == errSecItemNotFound, has(name) else { return updated == errSecSuccess }
        // Only a synced one was there: a sign-in's token is this device's alone.
        keepApart(name)
        return save(key, for: name)
    }

    /// Whether `provider`'s key syncs with iCloud Keychain.
    static func isSynced(_ provider: String) -> Bool {
        !there(provider, synced: false) && syncedItem(provider).map { there($0, synced: true) } == true
    }

    private static func there(_ provider: String, synced: Bool) -> Bool {
        var query = base(provider)
        query[kSecAttrSynchronizable as String] = synced
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        return SecItemCopyMatching(query as CFDictionary, nil) == errSecSuccess
    }

    /// Saves `key` for `provider` (trimmed), replacing any; an empty one removes it. `synced` puts
    /// it in iCloud Keychain, else it stays on this device only. False when the Keychain didn't
    /// take it, or didn't let the old one go (that one stays). Beside this device's own key, one
    /// another device syncs under the same name is left as it is (`keepApart`).
    @discardableResult
    static func save(_ key: String, for provider: String, synced: Bool = false) -> Bool {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if there(provider, synced: false) { keepApart(provider) }
        if synced, !key.isEmpty, syncedItem(provider) == nil {
            guard !there(provider, synced: true) else { return false }
            // The other device's is gone, so its place is free.
            UserDefaults.standard.set(parted().filter { $0 != provider }, forKey: partedKey)
        }
        let place = syncedItem(provider)
        guard delete(provider, synced: false), place.map({ delete($0, synced: true) }) ?? true else { return false }
        defer { DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: provider) } }
        guard !key.isEmpty else { return true }
        var item = base(synced ? place ?? provider : provider)
        item[kSecValueData as String] = Data(key.utf8)
        item[kSecAttrSynchronizable as String] = synced
        // A synced item can't be "this device only"; both wait for the first unlock.
        item[kSecAttrAccessible as String] = synced ? kSecAttrAccessibleAfterFirstUnlock : kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    private static func delete(_ item: String, synced: Bool) -> Bool {
        guard !KeychainRefusal.services.contains(service) else { return false }
        var gone = base(item)
        gone[kSecAttrSynchronizable as String] = synced
        return [errSecSuccess, errSecItemNotFound].contains(SecItemDelete(gone as CFDictionary))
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
