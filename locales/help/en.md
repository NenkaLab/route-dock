# Getting started

RouteDock runs proxies, VPN servers and tunnels side by side. On the canvas you link **inbound** blocks, where traffic enters, to **outbound** blocks, where it leaves. One path from an inbound to an outbound is a **card**, and each card is turned on and off on its own.

## Make a card

1. Press **New card** on **Home**.

2. Choose who uses it: **Apps on this PC**, **Whole PC** or **Phone and other devices**.

3. Choose where it goes out: straight out, a share link, a subscription, a proxy server you know, or a block already on the canvas.

4. Check the name and port, then press **Make and run**. RouteDock starts the card and tests the connection.

## Use the card

- **Browsers and apps**: right-click the inbound block → **Connect clients** → **Copy address/link for clients**, and enter it in the app's proxy settings.
- **The whole PC**: right-click an HTTP or SOCKS5 + HTTP inbound → **Connect clients** → **Use as the PC proxy**. The previous setting comes back when the card stops or RouteDock quits.
- **Programs without a proxy setting**: use a **Port forward** inbound for one address, or a **TUN** inbound for every program.
- **Phones and other PCs**: see the chapter Other devices.

## The switch on Home

The large switch on **Home** covers every card. When it is off, running cards refuse new connections and close the open ones. Each card keeps its own state.

## Tray

- Closing the window leaves the cards running in the tray. To quit instead, turn on **Quit with the X button** under Settings → **Display**.
- Left-click the tray icon for the status panel: the main switch, speed, IF switches and groups.
- Right-click it for the menu: cards, **Stop all** and **Quit**.

# Canvas

## Add and link blocks

- Press **+** on the toolbar, or right-click an empty spot, to add a block.
- Drag from an output pin to another block's input pin to link them.
- Double-click a block to edit it. Right-click it to run, copy, test or group it.
- Move the view with the middle mouse button and zoom with the wheel. **Fit** shows every block.

## Lines

- Drag a line by its end to move it to another pin. Drop it on an empty spot to cut it.
- Double-click a line to add a bend point, and select the point and press Delete to remove it.
- **Line shape** in the canvas menu switches between curves, right angles and straight lines. A line's own menu changes only that line.
- With **Traffic flow** on, lines get thicker with the traffic they carry.

## Tidy up

- **Group blocks** puts the selected blocks in a named box that folds into one block. Hold Alt while dragging to move a block into or out of the box.
- **Pass-through** collects many lines in one box, and a **Wireless pair** links two distant blocks without a line.
- **Note** puts text on the canvas, and **Minimap** shows the board and its zones in a corner; on a large board, only what is around the view. The button at its lower right opens a **map** over the whole canvas: scroll to zoom, drag to move, and click a zone or an empty place to go there.
- With **Snap to grid** on, blocks, line points and notes keep to the grid as you drag them.
- The top right shows **where the middle of the view is**: the chunk, then the place in it. Click it to go to other coordinates. A chunk is 16 × 16 grid cells with a thin + in its middle, and a hatched border marks the end of the canvas.
- **Zone** in the canvas menu names an area. Drag to paint its chunks (hold Shift for a box), then give it a name and a colour. The zone in the middle of the view shows beside the coordinates, and with two or more zones a list button left of the toolbar (at the right on a small screen) takes you to them. Right-click inside a zone to change or delete it.

## Reuse blocks

- **Snippets** keep a copy of the selected blocks. Every copy you insert is independent, and passwords have to be entered again.
- **Prefabs** stay linked. After changing one copy, apply the changes to every copy from its **Prefab** menu. What you changed by hand in the other copies stays.
- **Profiles** keep whole boards under names, such as Home and Work. Switching saves the current board first.
- **Import a Clash / sing-box config** turns its servers, groups and rules into blocks. What has no matching block is listed in the log.
- Profiles, snippets and prefabs can be saved to a file. A profile file always has a password. Without a password, a snippet or prefab file leaves out passwords and keys, but server addresses stay readable.

## Inspection mode

**Check a connection** tells whether one block reaches another, and why not. **Test rules** takes a site or address and names the rule that applies to it.

## Keys

| Key | Action |
|---|---|
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+F | Find a block |
| Ctrl+A | Select all |
| Ctrl+D | Duplicate |
| Ctrl+G | Group |
| F2 | Rename |
| Enter | Edit |
| Delete | Delete |
| Arrow keys | Move the selected blocks |
| Ctrl+arrow keys | Go to the next block |
| Ctrl+0 | Fit |

# Blocks

## Inbound

| Type | Notes |
|---|---|
| SOCKS5, HTTP, SOCKS5 + HTTP | Optional user name and password. HTTP and SOCKS5 + HTTP can be the PC proxy |
| SOCKS4 / 4a | No password, so use it on this PC only |
| HTTPS | An HTTP proxy over TLS |
| Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS server | Clients connect with a share link or QR code |
| WireGuard, OpenVPN server | Add a device, then hand over its `.conf` or `.ovpn` file |
| Port forward | Sends one port to a fixed address, over TCP, UDP or both |
| DNS server | Answers this PC or other devices |
| TUN | Takes the traffic of every program, of chosen ones, or of all but those. Needs administrator rights |

- **Listen address**: `127.0.0.1` accepts this PC only, `0.0.0.0` accepts other devices too.
- **Detect site names** reads the site name from the connection, so domain rules also work for programs that connect by IP address.
- **PAC file port** serves an automatic proxy file at `http://<address>:<port>/proxy.pac`.
- A card can have a schedule, a monthly limit, and its own DNS and allowed domains.
- The DNS lookups of programs a TUN card does not take still go through the card. A VPN with a kill switch may block new connections into the TUN.

## Outbound

| Type | Notes |
|---|---|
| Direct | Straight from this PC. The network card and IPv4 / IPv6 order can be chosen |
| HTTP, HTTPS, SOCKS4, SOCKS5 | A proxy server |
| Shadowsocks | 2022 and AEAD ciphers, with obfs, v2ray-plugin or ShadowTLS |
| Hysteria2, Hysteria | QUIC. Hysteria2 supports Salamander and port hopping |
| VLESS, VMess, Trojan | TLS, WebSocket, gRPC, HTTPUpgrade, HTTP and QUIC. VLESS also has REALITY and Vision |
| AnyTLS, TUIC | TLS and QUIC tunnels |
| WireGuard | Reads a `.conf` file |
| SSH | Password or private key. TCP only |
| Subscription | Loads a provider's server list, and uses the fastest server or the one you pick |
| Group | Several outbounds as one |
| Block | Refuses connections in the way you choose |

- **Through** sends the outbound's own connection through another outbound.
- **Network interface** chooses the network card, a VPN adapter or a Direct line.
- **Detect from server** fills in the SNI and shows the certificate's fingerprint. For a self-signed certificate, turn verification off and pin the fingerprint.
- **Check connection** tests the settings in the editor before they are saved.

## Share links and subscriptions

- Copy a share link and choose **From a share link (clipboard)** in the canvas menu to add it as a block. It reads `ss`, `vless`, `vmess`, `trojan`, `anytls`, `tuic`, `hysteria2`, `hysteria`, `socks` and `http` links.
- A subscription reads lists of share links and Clash YAML. If the list is empty, change **Fetch as** to Clash or v2rayN.

# Routing

## Router

Rules are checked from the top and the first match wins. Traffic that matches no rule goes to **Default**.

1. Right-click the canvas → **Add router** → **Router**.

2. Link a card to its input, then double-click the router.

3. Press **Add rule** and choose a template or an empty rule. Add conditions with **Add condition**.

4. Under **then →**, choose where matching traffic goes.

| Condition | Example |
|---|---|
| Domain | `example.com`, with or without subdomains |
| Domain keyword | `video` |
| IP / range | `10.0.0.0/8` |
| GeoIP country | `kr, jp` |
| Geosite category | `netflix, category-ads-all` |
| Destination port | `443, 8000-9000` |
| Program | `chrome.exe`. This PC only |
| Client IP / range | `192.168.0.10` |
| From cards | Only traffic from the cards you name |
| Rule list | A sing-box, Clash, AdGuard or hosts list from a URL or file |

Within one rule, any one of the destination conditions (domain, IP, country, category, list) is enough. Port, program, client and card must match as well.

## IF

An IF block has two outputs, **then** and **else**. It decides by a condition or by a switch you flip by hand. With the outbound on **then** and Block on **else**, the switch works as a kill switch. It can also be flipped from Home, the tray, a hotkey, a schedule or a routine.

## Group

- **Fastest automatically**: measures the members and uses the fastest.
- **Failover in order**: moves to the next member when the current one stops answering.
- **Manual (choose one)**: uses the member you pick, also from the tray or a hotkey.

## DNS

A DNS block sits right behind a card and handles its lookups: several servers (UDP, TCP, DoT, DoH, DoQ, HTTP/3), rules by domain, and fixed records. Each server can be asked through its own outbound.

## Chains

Choose another outbound under **Through** to connect through it. Some combinations do not work:

- Hysteria and Hysteria2 cannot go through another outbound.
- WireGuard and TUIC need UDP, so they cannot go through an HTTP, HTTPS or SOCKS4 proxy.

# Other devices

## Let other devices connect

1. Set the inbound's listen address to `0.0.0.0`.

2. Set a user name and password. Without them, anyone on the network can use the card.

3. Right-click the block → **Connect clients** → **QR code for clients** or **Copy address/link for clients**, and add it on the device.

If the block says that Windows Firewall blocks other devices, choose **Allow in Windows Firewall** in its menu. To connect from outside, choose **Open the port on the router** in the menu (the router needs UPnP), or forward the port yourself. A card without authentication and a DNS card cannot be opened. WireGuard, Hysteria2 and TUIC use UDP.

## Subscription

Turn on **Subscription for other devices** under Settings → **Remote access** and add its address in the device's app. The running server cards arrive together. For Clash apps, add `/clash` to the address. WireGuard and OpenVPN are not included. The address carries the passwords, so keep it private.

## Web app

The web app is RouteDock's window in a browser. It needs the app lock and a web account.

1. Turn on the lock under Settings → **App lock**.

2. Under Settings → **Remote access**, add an account and choose what it may do.

3. Turn on **Web app**. On this PC it opens at the address shown there.

4. To open it from a phone or another PC, choose a certificate under **HTTPS** and turn on **Other devices**.

- With a self-signed certificate, browsers warn at the first visit. With a domain, Let's Encrypt gets a trusted certificate and renews it. If you add the DNS records by hand, it reminds you to renew instead.
- **Only registered devices** makes a new device wait until you approve it.
- **Only devices connected to a card** accepts only devices already connected to a card on this PC.
- On Windows, the **Windows Firewall** row shows whether other devices are let in, and allows them or stops allowing them.
- To reach it from the internet, choose **Open port** in the **Router port** row and use the address shown. The router needs UPnP and a public address. The port closes when RouteDock quits.
- **Certificate for other devices** shows the sign-in page only to devices with a file made here.
- **My account** in the browser changes the password and adds a two-step code or a passkey. Passkeys need a domain and a trusted certificate.
- People who have the canvas open see each other's pointers, what each has selected, and blocks, lines and notes as they are moved. Click a circle at the top left to go to that pointer, or right-click it to follow it. The PC's window can also **Lock editing** for somebody, on all devices of that account, or **Sign them out**.
- **Chat**: with others on the canvas and no block selected, press Enter or the chat button at the lower right. Enter sends. Only those who have the canvas open get a message; it is not saved, so people who come later do not see it.
- Saved passwords and keys are never sent to the browser.

# Automation

## Routines

A routine does its steps in order when something starts it. Press **Add a routine** on the **Routines** page.

| Part | What to set |
|---|---|
| **When** | What starts it: a time, a network, an address that answers, a card, a switch, another routine. Without one, it runs only with **Run now** |
| **Only if** | Conditions checked just before it starts |
| **What it does** | Steps: load a profile, turn a card, switch or RouteDock on or off, pick a group member, notify, wait, or choose with **If** |
| **When it is over** | Leave everything, put back what it changed, or do other steps |

- **This network** fills in the network you are on, and **Check now** tries an address at once.
- **Not** reverses a condition.
- While a TUN card runs, choose a network adapter for address checks. Otherwise the TUN itself can answer.

## Schedules

Cards, IF switches and manual groups each have a **Schedule** in their editor. It follows this PC's clock while RouteDock runs.

## Hotkeys and shortcuts

- **Hotkeys** under Settings → **System and startup** work in any program: turn RouteDock on or off, flip a switch, or move a group to its next member.
- On Windows, **Make a desktop shortcut** in the menu of a card, a switch or a routine puts that action on the desktop. While RouteDock is locked, it asks to unlock for that action only.

## Command line

`routedock-ctl` controls the running RouteDock from a terminal or script.

| Command | Action |
|---|---|
| `routedock-ctl status` | Show cards, switches and groups |
| `routedock-ctl start <card>` | Start a card. Also `stop` and `restart`, and `all` for every card |
| `routedock-ctl switch <name> on` | Flip an IF switch. Also `off` and `toggle` |
| `routedock-ctl group <name> <member>` | Pick a group member |
| `routedock-ctl profile <name>` | Load a profile |
| `routedock-ctl routine <name> run` | Run a routine |

The full list is under Settings → **About** → **Command line**.

# Monitoring

## Statistics and connections

- **Statistics** shows traffic in total, per card or per exit, live or over the last hour, day or month.
- **Connections** lists the open connections with their program, card, rule and exit. They can be closed one by one or all at once.

## Network test

- **Connection test** opens well-known sites through a card and shows how long each step takes. You can add your own sites.
- **Speed test** measures download, upload and latency through a card or an exit. **Ping under load** shows how much the delay grows while the line is full.

## Checking an exit

Right-click an outbound block.

- **Test latency** and **Test speed (download and upload)** put the result on the block.
- **Check exit IP and DNS** shows the address sites see and the DNS servers in use, and warns when they are in different countries.
- **Watch exits** under Settings → **Cards and DNS** notifies you when an exit stops answering.

## Logs

- Filter by card and kind, or search with Ctrl+F.
- Right-click a connection → **Show its way on the canvas** to see the blocks it passed.
- Under Settings → **Logs and backup**, logs can be saved to files, with addresses hidden if you like. Warnings and errors are always kept for 7 days.

# Settings and backup

Changes take effect with **Apply** or Ctrl+S. Ctrl+F searches every setting.

## Startup and updates

- **Start at login** starts RouteDock in the tray.
- **Run as administrator** (Windows) avoids the permission prompt each time a TUN card starts.
- **Block external access** (Windows) adds a firewall rule that keeps other devices out of every card.
- **Check for updates automatically** looks once a day. Installed copies can update themselves.

## Backup

- **Back up the settings** saves blocks, settings, profiles, snippets and prefabs to one encrypted `.rdconf` file. It cannot be opened without its password.
- When restoring, **Replace** overwrites everything and **Add** puts the blocks beside yours. Profiles, snippets and prefabs replaced by the file do not come back with undo.
- Files from **Back up the settings automatically** open only for this user account. **Restorable on other PCs** removes that limit, but the file then contains the passwords as they are.
- Open only files from people you trust. Your traffic goes where the file says.

## Where settings are kept

| System | Folder |
|---|---|
| Windows | `%APPDATA%\RouteDock` |
| macOS | `~/Library/Application Support/RouteDock` |
| Linux | `~/.config/RouteDock` |

Set the environment variable `ROUTEDOCK_HOME` to use another folder. Passwords and keys are stored encrypted.

# App lock

The app lock encrypts all settings and asks to unlock when the window opens and before settings change. Cards keep running while it is locked.

## Turn it on

1. Add a way to unlock under Settings → **App lock**.

2. Write down the **Recovery phrase**. It opens the settings when every other way is lost. Without it, they cannot be recovered.

3. Set when to lock: after a time without input, or together with the computer.

## Ways to unlock

| Way | Works on |
|---|---|
| Password | Any PC |
| PIN | This PC and user account |
| Key file | Any PC. Keep it on a USB stick |
| Windows Hello, Touch ID, Fingerprint | This PC and user account |
| Security key (FIDO2), YubiKey | Any Windows PC |
| Phone passkey | This PC and user account |
| Trusted network, Company key server, This OS account | Starts the cards without asking. The window still asks |

Any one of them opens the lock, so add at least two.

## More protection

- **Two-step code** asks for a code from an authenticator app as well.
- **Admin lock** lets only the admin's ways change settings. The others can only open RouteDock.
- **Pause the lock** stops automatic locking for a time.
- **Wipe after failed attempts** deletes the settings after the number of wrong attempts you set.

# Direct line

A Direct line sends chosen blocks straight out through a network card, even while a VPN or TUN holds the whole PC's network.

Its traffic shows your real IP address and is not covered by the VPN's protection. On a company or school network it may break the rules, and you are responsible for using it.

## Set it up

1. Under Settings → **Direct line**, add a VM and choose its network card.

2. Read the notice, tick the box and create it. The first time, the VM image is downloaded.

3. In an outbound block's editor, choose the Direct line under **Network interface**.

## What it needs

| System | Needs |
|---|---|
| Windows, **Fast (Hyper-V)** | Pro, Enterprise or Education, and administrator rights |
| Windows, **Compatible (QEMU)** | Any edition. An extra download in the settings, and [Npcap](https://npcap.com) installed by you |
| Linux | `ip` (iproute2) and `pkexec`. Uses a network namespace instead of a VM |
| macOS | Apple Silicon |

With Hyper-V, the VM appears on the router as a separate device. If your provider gives only one address per line, it may not get one.

## When it does not connect

- **Check now** shows the VM's state and tests it at once.
- **Recover automatically** asks for the address again, then restarts the VM.
- If Hyper-V keeps failing, choose **Compatible (QEMU)** under **How the VMs run**.

# Troubleshooting

| Problem | What to do |
|---|---|
| A card does not start | Read the reason on the card. If the port is in use, change it or close the other program |
| It connects but no site opens | Check that the switch on Home is on, then the router's rules and the allowed domains. **Test rules** shows which rule applies |
| Other devices cannot connect | Set the listen address to `0.0.0.0`, allow it in the firewall, and forward the port if connecting from outside |
| Certificate or server name error | Press **Detect from server** in the outbound's editor |
| A subscription is empty | Change **Fetch as** to Clash or v2rayN |
| TUN does not start | Allow the administrator prompt. If it still fails, change the stack |
| IPv6 stops with TUN | Turn off **Strict route** |
| An exit is slow or unstable | Compare it with others using **Test latency** and **Speed test** |
| The app lock password is forgotten | Use another way to unlock or the recovery phrase |

## Get help

- Report a bug or suggest an idea: [open an issue](https://github.com/NenkaLab/route-dock/issues).
- Report a security problem [privately](https://github.com/NenkaLab/route-dock/security/advisories/new).
- Accessibility problems: [tell us here](https://github.com/NenkaLab/route-dock/issues/new?template=accessibility.yml).
