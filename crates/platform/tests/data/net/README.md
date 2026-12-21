# Address and route inputs (spec 20261210-141616-direct-link, probe P5, research R13)

Test inputs for the parsers and picks of `crates/platform/src/net.rs` (task T027).

| File | What | Origin |
|---|---|---|
| `linux-route.txt` | `/proc/net/route` | CachyOS PC, 2026-12-10, verbatim (private addresses only) |
| `linux-if_inet6.txt` | `/proc/net/if_inet6` | same PC and time, verbatim: no global IPv6 on that network |
| `linux-if_inet6-global.txt` | `/proc/net/if_inet6` | **synthetic**, in the kernel's format, addresses from `2001:db8::/32` |
| `windows-addresses.txt` | unicast addresses | Windows 11 PC, 2026-12-10, from `Get-NetIPAddress` |
| `windows-routes.txt` | default routes | same PC and time, from `Get-NetRoute` |

Expected picks:

- Linux: the default route (destination `00000000`) is on `enp3s0`, whose IPv4 is
  `192.168.0.30`. `linux-if_inet6.txt` gives no global IPv6.
- `linux-if_inet6-global.txt` (columns: address, interface index, prefix length, scope, flags,
  name; flags `0x01` temporary, `0x20` deprecated, `0x40` tentative, `0x80` permanent): the pick is
  `2001:db8:1:0:52c0:3f2d:b414:1453` (stable, flags `00`); not `2001:db8:1::10` (temporary),
  `2001:db8:1:0:a1b2:c3d4:e5f6:718` (temporary and deprecated), `fd00::abcd` (ULA),
  `2001:db8:1::99` (tentative) nor the link-local address.
- Windows: the default route is on interface 10 (a Hyper-V external switch, `vEthernet`), whose
  IPv4 is `192.168.0.10`. Interface 24 (`172.27.80.1`, Hyper-V's internal NAT switch) and the
  `169.254.x.x` addresses must never be picked. No global IPv6.
