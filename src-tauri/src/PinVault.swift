import Foundation
import CryptoKit
import Security

// The fixture never reads or writes a real Keychain item.
private let fixtureKey = SymmetricKey(size: .bits256)
private let keyLock = NSLock()
private var cachedKey: SymmetricKey?

private func pinKey(create: Bool) -> SymmetricKey? {
    keyLock.lock()
    defer { keyLock.unlock() }
    if let key = cachedKey { return key }
    let item: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "app.glowsnip.desktop.pins",
        kSecAttrAccount as String: "pins-v1",
    ]
    var query = item
    query[kSecReturnData as String] = true
    var result: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &result)
    if status == errSecSuccess, let data = result as? Data, data.count == 32 {
        cachedKey = SymmetricKey(data: data)
    } else if status == errSecItemNotFound && create {
        let key = SymmetricKey(size: .bits256)
        var attributes = item
        attributes[kSecValueData as String] = key.withUnsafeBytes { Data($0) }
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard SecItemAdd(attributes as CFDictionary, nil) == errSecSuccess else { return nil }
        cachedKey = key
    }
    return cachedKey
}

@_cdecl("gs_pin_cipher")
public func cipher(_ input: UnsafePointer<UInt8>, _ length: Int, _ output: UnsafeMutablePointer<UInt8>,
                   _ capacity: Int, _ seal: Bool, _ fixture: Bool) -> Int {
    guard let key = fixture ? fixtureKey : pinKey(create: seal) else { return -1 }
    let data = Data(bytes: input, count: length)
    do {
        let bytes: Data
        if seal {
            guard let combined = try AES.GCM.seal(data, using: key).combined else { return -1 }
            bytes = combined
        } else {
            bytes = try AES.GCM.open(AES.GCM.SealedBox(combined: data), using: key)
        }
        guard bytes.count <= capacity else { return -1 }
        bytes.copyBytes(to: output, count: bytes.count)
        return bytes.count
    } catch { return -1 }
}
