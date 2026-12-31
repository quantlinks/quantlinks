// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Registers the bundled LaunchDaemon through SMAppService (macOS 13+).
// Called by the signed app/installer flow; never embeds private keys or
// performs runtime self-elevation from the daemon service itself.
import Foundation
import ServiceManagement

@main
struct QuantlinksDaemonRegistrar {
    static func main() {
        let args = CommandLine.arguments
        let action = args.count > 1 ? args[1] : "register"
        let plists = ["org.quantlinks.netd.plist", "org.quantlinks.tun-helper.plist"]
        for plist in plists {
            let service = SMAppService.daemon(plistName: plist)
            do {
                if action == "unregister" {
                    try service.unregister()
                    print("unregistered \(plist)")
                } else {
                    try service.register()
                    print("registered \(plist) status=\(service.status.rawValue)")
                }
            } catch {
                fputs("SMAppService \(action) failed for \(plist): \(error)\n", stderr)
                exit(1)
            }
        }
    }
}
