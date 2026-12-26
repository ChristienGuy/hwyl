// Checks update signatures as the app will, with only the public key: Sparkle's sign_update needs
// the private one, so it can't notice that it was the wrong one.
//
// usage: update-key.swift check <public key> <file> <signature>
//        update-key.swift check-update <public key> <DMG> <signed appcast.xml> <bundle ID> <oldest macOS>
//            prints the version it offers and the address of the download
//        update-key.swift public <private key file>    prints its public key
import CryptoKit
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func read(_ path: String) -> Data {
    guard let data = FileManager.default.contents(atPath: path) else { fail("Can't read \(path).") }
    return data
}

func check(_ encoded: String, _ data: Data, _ signature: String, _ name: String) {
    guard let raw = Data(base64Encoded: encoded),
          let key = try? Curve25519.Signing.PublicKey(rawRepresentation: raw)
    else { fail("\"\(encoded)\" isn't a public key for updates.") }
    guard let signature = Data(base64Encoded: signature), key.isValidSignature(signature, for: data)
    else { fail("\(name) isn't signed with the private key that belongs to \(encoded).") }
}

let args = Array(CommandLine.arguments.dropFirst())
switch (args.first, args.count) {
case ("check", 4):
    check(args[1], read(args[2]), args[3], args[2])
case ("check-update", 6):
    let dmg = read(args[2]), feed = read(args[3])
    // The feed's signature is of everything before it: SPUExtractSignedFeed.m
    guard let block = feed.range(of: Data("<!-- sparkle-signatures:\n".utf8), options: .backwards),
          let line = String(decoding: feed[block.upperBound...], as: UTF8.self)
              .split(separator: "\n").first(where: { $0.hasPrefix("edSignature: ") })
    else { fail("\(args[3]) isn't signed.") }
    check(args[1], feed[..<block.lowerBound], String(line.dropFirst("edSignature: ".count)), args[3])
    guard let xml = try? XMLDocument(data: feed),
          let items = try? xml.nodes(forXPath: "/rss/channel/item"), items.count == 1,
          let version = (try? items[0].nodes(forXPath: "sparkle:version"))?.first?.stringValue,
          let download = (try? items[0].nodes(forXPath: "enclosure"))?.first as? XMLElement,
          let url = download.attribute(forName: "url")?.stringValue,
          let size = download.attribute(forName: "length")?.stringValue,
          let signature = download.attribute(forName: "sparkle:edSignature")?.stringValue
    else { fail("\(args[3]) doesn't offer exactly one update.") }
    // Without the first every app refuses the feed. Without the others, Macs that can't run the update
    // would install it.
    func require(_ name: String, _ place: String, _ wanted: String) {
        let found = ((try? xml.nodes(forXPath: "\(place)/sparkle:\(name)")) ?? []).map { $0.stringValue ?? "" }
        if found != [wanted] { fail("\(args[3]) has \(name) \(found), not \(wanted).") }
    }
    // Sparkle compares three numbers.
    let macos = args[5].components(separatedBy: ".") + ["0", "0"]
    require("bundleIdentifier", "/rss/channel", args[4])
    require("minimumSystemVersion", "/rss/channel/item", macos.prefix(3).joined(separator: "."))
    require("hardwareRequirements", "/rss/channel/item", "arm64")
    if size != String(dmg.count) { fail("\(args[3]) says \(args[2]) has \(size) bytes, not \(dmg.count).") }
    check(args[1], dmg, signature, args[2])
    print(version, url)
case ("public", 2):
    let text = String(decoding: read(args[1]), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    guard let raw = Data(base64Encoded: text),
          let key = try? Curve25519.Signing.PrivateKey(rawRepresentation: raw)
    else { fail("\(args[1]) doesn't hold a private key.") }
    print(key.publicKey.rawRepresentation.base64EncodedString())
default:
    fail("usage: check <public key> <file> <signature> | check-update <public key> <DMG> <appcast> <bundle ID> <oldest macOS> | public <private key file>")
}
