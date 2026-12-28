# UPnP IGD test data

Test inputs for a UPnP IGD client (device description parser and SOAP response parser).
Collected 2026-12-10. Every file is either a verbatim capture from a public source or is
derived from miniupnpd source code, as marked below. Nothing was invented.

Kinds:

- **capture**: bytes as the device sent them, decoded from an exact log representation
  (Python `b'...'` repr, Go `%q` string, C# debugger string or a test fixture file). Byte-exact
  unless the line says otherwise.
- **capture, reformatted**: the device's content, but the poster re-indented or re-wrapped it.
  Element content is real; whitespace between elements is not the device's.
- **derived**: built from the string templates in miniupnpd `upnpsoap.c` at commit
  `9d820440bbeb3374049a69f8c5edec045b1ae4be` (github.com/miniupnp/miniupnp, BSD-3-Clause).
  Template text is exact; the values (IP, ports, IDs, description) are sample values.

## Masking

Values that could identify a real person's device were replaced; nothing else was changed.

- UUIDs that looked device-specific became `00000000-0000-4000-8000-0000000000NN` (NN keeps
  each file's UUIDs distinct and in the same order).
- MAC addresses, including MACs embedded in UUIDs/UDNs, became addresses from the
  documentation range `00:00:5e:00:53:xx` (RFC 7042), in the original's case and separators.
- Public IP addresses became `203.0.113.x` (RFC 5737). Where the poster had already partly
  redacted an address (ARRIS, libupnp and TP-Link ER605 files), it was replaced too.
- Serial numbers: the LiveBox serial became `LK0000000000000`; the ARRIS serial (already
  partly redacted by its poster) became `MH2XXXXL0000`.
- The Fritz!Box hostname (user-chosen, appears in friendlyName) became `fritzbox`.
- Kept on purpose: private LAN addresses (192.168.x.x, 10.x), `1.2.3.4` (an obvious dummy in
  a miniupnpc fixture), UUIDs already redacted by their posters (`XX:XX:...`,
  `just-a-test-udn`), and the TP-Link UDN `9f0865b3-f5da-4ad5-85b7-7404637fdf37`, which is a
  firmware constant: it appears in the WR841N v14 firmware file and in the WR1043ND capture.

Masking changes lengths, so a masked file no longer matches the original Content-Length.

## Device descriptions

| File | Source | License | Kind | Services (controlURL) |
|---|---|---|---|---|
| `desc-miniupnpd.xml` | OpenWrt, MiniUPnPd 2.3.7, IGDv2. https://github.com/Snowman-scott/gatecrash/blob/612641c4769d0bbe32ed6a3ca2a26d5ef2608da1/tmp.xml | repo GPL-3.0 (device output) | capture, reformatted (tab indented, `<root` split over two lines; miniupnpd itself sends no whitespace) | WANIPConnection:2 `/ctl/IPConn`, WANIPv6FirewallControl:1 `/ctl/IP6FCtl` |
| `desc-miniupnpd-asus-rtac87u.xml` | ASUS RT-AC87U, Asuswrt-Merlin 384.13, miniupnpd 20200628, IGDv1. https://github.com/zapek/Xeres/blob/27ca90dbc71d9c16f88be2aa3c38f50c42ae47f3/app/src/test/resources/upnp/routers/RT-AC87U.xml | GPL-3.0 | capture, reformatted (4-space indent) | WANIPConnection:1 `/ctl/IPConn` |
| `desc-fritzbox.xml` | FRITZ!Box 7590 AX, FRITZ!OS 8.20, `igddesc.xml`. nicotine-plus issue #3487 (body), https://github.com/nicotine-plus/nicotine-plus/issues/3487 | GitHub issue text, no license | capture (Python bytes repr) | WANIPConnection:1 `/igdupnp/control/WANIPConn1`, WANIPv6FirewallControl:1 `/igd2upnp/control/WANIPv6Firewall1` |
| `desc-fritzbox-igd2.xml` | same box, `igd2desc.xml`, same issue | as above | capture | WANIPConnection:2 `/igd2upnp/control/WANIPConn2`, WANIPv6FirewallControl:1 `/igd2upnp/control/WANIPv6Firewall1` |
| `desc-fritzbox-7590-fritzconnection.xml` | FRITZ!Box 7590 `igddesc.xml` test fixture. https://github.com/kbr/fritzconnection/blob/29e6cb34426706cda050b29cc9925b14859764d3/fritzconnection/tests/xml/igddesc.xml | MIT | capture (fixture; root UDN already edited upstream to `just-a-test-udn`) | WANIPConnection:1 `/igdupnp/control/WANIPConn1`, WANIPv6FirewallControl:1 `/igd2upnp/control/WANIPv6Firewall1` |
| `desc-tplink.xml` | TP-Link SMB ER605 v2. tailscale issue #7377, https://github.com/tailscale/tailscale/issues/7377#issuecomment-1454859771 | GitHub issue text | capture (Go %q string) | WANIPConnection:1 `/ipc1677027382214178` |
| `desc-tplink-wr1043nd.xml` | TP-Link TL-WR1043ND. https://github.com/povilasb/pyigd/blob/a4e872af2fc6de508ddf41eb4b126627d00988ae/tests/fixtures/igd_info_resp.xml | MIT | capture (fixture) | WANIPConnection:1 `/ipc` |
| `desc-tplink-wr841n-firmware.xml` | TP-Link TL-WR841N v14 firmware file `/var/tmp/upnpd/gatedesc.xml`. https://github.com/JulianOzelRose/TL-WR841N-v14/blob/3bb0c03257154739cbc3f79ef6dd89a8dc9f213a/File%20system/var/tmp/upnpd/gatedesc.xml | no license stated | verbatim file from firmware | WANIPConnection:1 `/upnp/control/WANIPConn1` |
| `desc-linksys-wag200g.xml` | Linksys WAG200G. miniupnpc test file, https://github.com/miniupnp/miniupnp/blob/9d820440bbeb3374049a69f8c5edec045b1ae4be/miniupnpc/testdesc/linksys_WAG200G_desc.xml (added in 725632f27dfe) | BSD-3-Clause | capture (fixture) | WANPPPConnection:1 `/upnp/control/WANPPPConn1` |
| `desc-livebox.xml` | Orange "new LiveBox". https://github.com/miniupnp/miniupnp/blob/9d820440bbeb3374049a69f8c5edec045b1ae4be/miniupnpc/testdesc/new_LiveBox_desc.xml (added in 6e8106688cc7) | BSD-3-Clause | capture (fixture) | WANPPPConnection:2 at `/87895a19/upnp/control/WANIPConn1` (sic), WANIPv6FirewallControl:1 `/87895a19/upnp/control/WANIPv6FwCtrl1` |
| `desc-arris-nvg578lx.xml` | ARRIS NVG578LX (Netopia). tailscale issue #15223 (body), https://github.com/tailscale/tailscale/issues/15223 | GitHub issue text | capture (Go %q string) | WANIPConnection:1 `/wipc_cont` and WANPPPConnection:1 `/wpppc_cont` in the same WANConnectionDevice |

## SOAP responses

| File | Source | License | Kind |
|---|---|---|---|
| `soap-GetExternalIPAddress.xml` | miniupnpc fixture https://github.com/miniupnp/miniupnp/blob/9d820440bbeb3374049a69f8c5edec045b1ae4be/miniupnpc/testreplyparse/GetExternalIPAddress.xml (added in 59d98199c514) | BSD-3-Clause | capture (fixture) |
| `soap-GetExternalIPAddress-tplink-er605.xml` | TP-Link ER605, https://github.com/tailscale/tailscale/issues/7377#issuecomment-1454859771 | GitHub issue text | capture (Go %q) |
| `soap-GetExternalIPAddress-arris.xml` | ARRIS NVG578LX, https://github.com/tailscale/tailscale/issues/15223 | GitHub issue text | capture (Go %q) |
| `soap-GetExternalIPAddress-libupnp-wanppp.xml` | router running "Portable SDK for UPnP devices/1.6.18" (libupnp), WANPPPConnection:1. https://github.com/lontivero/Open.NAT/issues/30#issuecomment-132041612 | GitHub issue text | capture from a .NET trace log (HTML entities decoded). Whitespace not verifiable: logged Content-Length 343 does not fit the text, so the trace may have dropped bytes |
| `soap-GetExternalIPAddress-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `GetExternalIPAddress` + `BuildSendAndCloseSoapResp` | BSD-3-Clause | derived |
| `soap-GetSpecificPortMappingEntry.xml` | miniupnpc fixture https://github.com/miniupnp/miniupnp/blob/9d820440bbeb3374049a69f8c5edec045b1ae4be/miniupnpc/testreplyparse/GetSpecificPortMappingEntryResp.xml (added in af085e8276b6) | BSD-3-Clause | capture (fixture; origin router not stated) |
| `soap-GetSpecificPortMappingEntry-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `GetSpecificPortMappingEntry` | BSD-3-Clause | derived |
| `soap-GetStatusInfo-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `GetStatusInfo` | BSD-3-Clause | derived |
| `soap-GetFirewallStatus-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `GetFirewallStatus`, with its firewall off | BSD-3-Clause | derived |
| `soap-AddPortMapping.xml` | FRITZ!Box 7590 AX, WANIPConnection:2. https://github.com/nicotine-plus/nicotine-plus/issues/3487#issuecomment-3367982637 | GitHub issue text | capture (Python bytes repr) |
| `soap-AddPortMapping-mikrotik.xml` | MikroTik RouterOS. https://github.com/nicotine-plus/nicotine-plus/issues/2200#issuecomment-1272337219 | GitHub issue text | capture (Python bytes repr); 282 bytes, equal to the CONTENT-LENGTH: 282 of another MikroTik capture in tailscale issue #9343 |
| `soap-AddPortMapping-tplink-er605.xml` | TP-Link ER605, https://github.com/tailscale/tailscale/issues/7377#issuecomment-1454859771 | GitHub issue text | capture (Go %q) |
| `soap-AddPortMapping-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `AddPortMapping` | BSD-3-Clause | derived |
| `soap-DeletePortMapping.xml` | Mono.Nat maintainer's router (model not stated), debugger string. https://github.com/alanmcgovern/Mono.Nat/issues/27 (comment by alanmcgovern, 2020-08-15 21:13) | GitHub issue text | capture (C# string escapes decoded). Identical to the miniupnpd-derived file |
| `soap-DeletePortMapping-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `DeletePortMapping` | BSD-3-Clause | derived |
| `soap-DeletePortMapping-broken-unbound-prefix.xml` | unnamed router, `xmlns:u0` declared but `u:` used (invalid XML). https://github.com/StevenLooman/async_upnp_client/issues/221#issuecomment-1982005327 | GitHub issue text | capture as printed by Python `print()` (trailing newline is print's) |
| `soap-DeletePortMapping-broken-namespace.xml` | unnamed router, `xmlns:u="DeletePortMapping"`. https://github.com/alanmcgovern/Mono.Nat/issues/27 (body) | GitHub issue text | capture from a one-line log; the space after `?>` is probably a flattened CRLF |
| `soap-AddPinhole.xml` | miniupnpd 2.0 on OpenBSD 6.0. https://github.com/miniupnp/miniupnp/issues/228#issuecomment-276184020 | GitHub issue text | capture; CRLFs restored per miniupnpd source and verified: 310 bytes = the logged Content-Length: 310 |
| `soap-AddPinhole-miniupnpd-src.xml` | from miniupnpd upnpsoap.c `AddPinhole` | BSD-3-Clause | derived |
| `soap-UpdatePinhole.xml` | from miniupnpd upnpsoap.c `UpdatePinhole` (no real capture found) | BSD-3-Clause | derived |
| `soap-DeletePinhole.xml` | from miniupnpd upnpsoap.c `DeletePinhole` (no real capture found) | BSD-3-Clause | derived |

## SOAP faults (HTTP 500)

| File | Source | License | Kind |
|---|---|---|---|
| `fault-718.xml` | unnamed router (format identical to miniupnpd `SoapError`). https://github.com/benoitc/erlang-nat/issues/26 | GitHub issue text | capture (Erlang `\"` escapes decoded) |
| `fault-725.xml` | MikroTik RouterOS. https://github.com/nicotine-plus/nicotine-plus/issues/2200#issuecomment-1272336546 | GitHub issue text | capture (Python bytes repr); 512 bytes, equal to CONTENT-LENGTH: 512 in the tcpdump capture below |
| `fault-725-mikrotik-tcpdump.http` | MikroTik hAP ac3, RouterOS 7.11.2, full HTTP response from `tcpdump -A`. https://github.com/tailscale/tailscale/issues/9343 (body) | GitHub issue text | capture, as pasted: CRLFs became LF in the paste |
| `fault-606.xml` | libupnp 1.6.18 router ("Action not authorized"). https://github.com/lontivero/Open.NAT/issues/30#issuecomment-132041612 | GitHub issue text | capture (.NET trace, HTML entities decoded); 419 bytes = logged Content-Length: 419 |
| `fault-606-fritzbox.xml` | FRITZ!Box 7590 AX, IGDv2 AddPortMapping, description "Unknown Error Code". https://github.com/nicotine-plus/nicotine-plus/issues/3487 (body) | GitHub issue text | capture (Python bytes repr) |
| `fault-501.xml` | from miniupnpd upnpsoap.c `SoapError(h, 501, "Action Failed")` (no real capture found) | BSD-3-Clause | derived |
| `fault-402-tplink-er605.xml` | extra: TP-Link ER605, `SOAP-ENV:` prefix. https://github.com/tailscale/tailscale/issues/7377#issuecomment-1454838932 | GitHub issue text | capture (Go %q) |
| `fault-402-arris.xml` | extra: ARRIS NVG578LX, `SOAP:` prefix. https://github.com/tailscale/tailscale/issues/15223 | GitHub issue text | capture (Go %q) |

## HTTP status lines and headers (where the source has them)

- **miniupnpd** (upnphttp.c `httpresphead` + `BuildHeader_upnphttp`): `<request HTTP version> 200 OK`
  or `... 500 Internal Server Error`, then `Content-Type: text/xml; charset="utf-8"`,
  `Connection: close`, `Content-Length: N`, `Server: <OS>/<ver> UPnP/1.1 MiniUPnPd/<ver>`,
  `Ext:` (empty), optionally `Date:` and `Content-Language:`, then an empty line. Real example
  from issue #228: `Server: OpenBSD/6.0 UPnP/1.1 MiniUPnPd/2.0`, `Ext:` empty.
- **MikroTik**: see `fault-725-mikrotik-tcpdump.http`. Upper-case header names,
  `SERVER: RouterOS/7.11.2UPnP/1.0 MikroTik UPnP/1.0` (no space before `UPnP`), empty `EXT:`.
- **libupnp 1.6.18** (Open.NAT #30, header order as .NET logged it, may not be wire order):
  `HTTP/1.1 500 Internal Server Error`, `EXT:` empty, `X-User-Agent: redsonic`,
  `Content-Length: 419`, `Content-Type: text/xml; charset="utf-8"`, `Date: ...`,
  `Server: Linux/2.6.28.8, UPnP/1.0, Portable SDK for UPnP devices/1.6.18`. The
  GetExternalIPAddress answer was `200 OK` with `Content-Length: 343`.
- **TP-Link ER605, ARRIS**: only the status code is logged: 200 for success, 500 for faults.
  SSDP Server headers: `TP-Link SMB ER605, UPnP/1.0`; `NT/5.0 UPnP/1.0 NVG578LX/9.5.0h4d134_YouFibre`.
- **FRITZ!Box**: response headers not logged. SSDP: `Server: <hostname> UPnP/1.0 AVM FRITZ!Box 7590 AX 259.08.20`,
  `Ext: ` (with a trailing space), description at `http://<box>:49000/igddesc.xml` and `/igd2desc.xml`.

## Found but not used

- `tests/fixtures/tp-link-igd.xml` in hackerchai/natwg (MIT): TP-Link TL-7DR7290, UDN already
  replaced with a dummy; same layout as the ER605, with a padded presentationURL.
- duimxc/TL-XDR6080 `web/upnp/igd.xml`: a firmware template with placeholders, not a capture.
- syncthing `lib/upnp/upnp_test.go`: a hand-indented 725 fault fixture; the MikroTik captures are better.
- MikroTik forum thread 92443: only the `<UPnPError>` fragment of a 725 fault.
- offbynull/portmapper tests: hand-written pinhole responses.
