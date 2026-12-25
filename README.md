# eva-core for Marquee Player

A plugin for [Marquee Player](https://github.com/OffbeatDX/MarqueePlayer) that brings eva-core
into the app. eva-core is a server that runs beside Navidrome: it finds music your library
lacks, gets it through Lidarr, and picks artists for you.

- **Discover**: the artists eva-core picks for you, and why. Open one to see its releases.
- **Search**: artists in your library or not, under the app's own results.
- **An artist's releases**: what is here, what is on its way and what is missing. Ask for one
  release or all of them: an admin's go to Lidarr at once, anyone else's wait for an admin.
- **Requests**: what you asked for and what became of it, to withdraw while it waits. An admin
  also approves or declines everyone's, with a reason.
- **Downloads**: what is on its way and how far, what is searched for, was not found, or is
  held back.

## What you need

- A Marquee Player with plugins. They are not in a release yet: build the
  [`feat/plugin-support`](https://github.com/Ryabb/MarqueePlayer/tree/feat/plugin-support)
  branch, at the commit `Cargo.toml` names or later.
- eva-core, set up, with its `/rest` passthrough on (as its server install has it). The plugin
  is written for the API of 2.23.2. With a real 2.23.3 its pages have been read and
  a release fetched; requests from others, answering them and searching again have been tried
  only against the stand-in in `mock/`.
- **Marquee Player signed in at eva-core's own address**, not Navidrome's. eva-core passes your
  music on from Navidrome, and the plugin may only reach the server the app is signed in to, at
  that very address and port. The plugin's page says so when it finds something else there.
- **An address without another sign-in in front of it.** Where a proxy asks for one first
  (Authelia or Cloudflare Access, say), neither Marquee Player nor the plugin can answer it. Use
  eva-core's own address on your network, or let `/api/v1/*` and `/rest/*` through the proxy:
  they are then guarded by eva-core's own sign-in alone.

## Install

1. Download `eva-core-<version>.zip` from the
   [releases](https://github.com/Ryabb/marquee-plugin-eva-core/releases) and unzip it into the
   plugins folder, so that it holds `eva-core/plugin.toml` and `eva-core/plugin.wasm`.
   Settings > Connections > Plugins has a button that opens the folder.
2. Start Marquee Player again, and turn **eva-core** on in Settings > Connections > Plugins.
3. Open **eva-core** in the sidebar and sign in with your Navidrome name and password.

## What it asks for, and why

| It asks for | Why |
| --- | --- |
| The server you are signed in to | It is where eva-core is; everything the plugin does goes there |
| `cdn-images.dzcdn.net` | The artist pictures, which eva-core points to at Deezer. The app fetches them, so Deezer sees your address and which pictures were asked for |
| What you search for | To look the name up beyond your library's own. It is sent to eva-core, which asks MusicBrainz |

Your password is sent to eva-core once, to sign in, and is not kept. What is kept is the
session eva-core gives, in the plugin's storage: a plain file in Marquee Player's data folder,
which your user account can read. Signing out, on the plugin's page or of the server, removes
it. Over plain `http://` the password can be read on the way, and the page says so.

The plugin reads a page again by itself only while something on it is on its way, and for ten
minutes after you last used it; a page of downloads goes on once a minute until they are done.

## When something is wrong

| It says | What to do |
| --- | --- |
| This server is not eva-core | Sign out in Settings > Library and sign in at eva-core's address |
| eva-core is not set up yet | Finish its setup in its web page |
| eva-core is not answering | It may be restarting after an update; the page tries again by itself for about a minute |
| A service eva-core asks is busy | Often MusicBrainz, after a few lookups in a row; the page tries again by itself for about two minutes |
| This eva-core is too old for this | Update eva-core |
| This eva-core has no Lidarr | An admin connects one in eva-core's settings |
| Held back, on a download | Import it in eva-core's web page: the plugin cannot |

Marquee Player's log (`marquee-player.log`) has the plugin's lines, starting `plugin eva-core`.

## Build

```sh
cargo test
./package.sh
```

`package.sh` needs the `wasm32-unknown-unknown` target, which `rust-toolchain.toml` names, and
leaves the plugin in `dist/eva-core/` and its zip beside it. To try it without a server, run
`python3 mock/eva_core.py`, sign in to `http://127.0.0.1:4600` in Marquee Player, and see the
top of that file for its users and the trouble it can make.

What the plugin API could not do yet, and what the plugin does instead, is in
[PLUGIN-API-GAPS.md](PLUGIN-API-GAPS.md).

## Licence

GPL-3.0-or-later, as Marquee Player and its plugin SDK are.
