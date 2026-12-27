import Foundation
import Security

/// Keychain services that take no change, as a test has it: what's said and kept when the Keychain
/// refuses can't be seen otherwise.
nonisolated enum KeychainRefusal {
    @TaskLocal static var services: Set<String> = []
}

/// Small records with tokens in them, one Keychain item each, on this device only: never synced,
/// never in a backup that another device could read.
nonisolated struct KeychainBox: Sendable {
    var service: String

    func read<T: Decodable>(_ account: String, as type: T.Type = T.self) -> T? {
        var query = base(account)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return try? JSONDecoder().decode(T.self, from: data)
    }

    /// Every record whose name starts with `prefix`.
    func all<T: Decodable>(_ prefix: String, as type: T.Type = T.self) -> [T] { names(prefix).compactMap { read($0) } }

    /// The records' own names, those that start with `prefix`, in order.
    func names(_ prefix: String = "") -> [String] {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecReturnAttributes as String: true,
            kSecMatchLimit as String: kSecMatchLimitAll,
        ]
        var out: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &out) == errSecSuccess, let items = out as? [[String: Any]] else { return [] }
        return items.compactMap { $0[kSecAttrAccount as String] as? String }.filter { $0.hasPrefix(prefix) }.sorted()
    }

    /// Writes the record whole, in place: what's there stays until the new one is in. False when
    /// the Keychain didn't take it.
    @discardableResult
    func write(_ value: some Encodable, _ account: String) -> Bool {
        guard !KeychainRefusal.services.contains(service), let data = try? JSONEncoder().encode(value) else { return false }
        let updated = SecItemUpdate(base(account) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if updated == errSecSuccess { return true }
        guard updated == errSecItemNotFound else { return false }
        var item = base(account)
        item[kSecValueData as String] = data
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(item as CFDictionary, nil) == errSecSuccess
    }

    /// False when the Keychain kept it.
    @discardableResult
    func remove(_ account: String) -> Bool {
        guard !KeychainRefusal.services.contains(service) else { return false }
        let s = SecItemDelete(base(account) as CFDictionary)
        return s == errSecSuccess || s == errSecItemNotFound
    }

    private func base(_ account: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: account,
         kSecAttrSynchronizable as String: false]
    }
}

nonisolated extension URLSession {
    /// For what's asked with an account's key or token: nothing about it stays in a cache, and no
    /// cookie set for one account goes along with another's.
    static let accounts: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil
        c.httpCookieStorage = nil
        return URLSession(configuration: c)
    }()
}
