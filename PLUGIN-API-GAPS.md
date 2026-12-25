# What the plugin API lacks for this plugin

Met while writing it against plugin API 1 (the commit `Cargo.toml` names), with what the plugin
does instead. The ones that cost the user most come first.

## Reaching eva-core

- **No address chosen by the user.** A manifest names its hosts, and `$server` is the signed-in
  server with its exact port. An eva-core at another address, or on another port of the same
  machine, cannot be reached. Instead: Marquee Player has to be signed in at eva-core's address.
  Would help: a host the user types in and allows in Settings.
- **A tile's picture is fetched without headers.** eva-core passes pictures on only with its
  session cookie. Instead: they come from Deezer's own host, which then sees the user. Would
  help: headers for a tile's `image`, sent only to a host the plugin may reach.
- **A picture's redirect to another host is not followed**, so covers from the Cover Art Archive
  cannot be shown at all. Instead: releases are rows without covers. The few artist pictures
  eva-core points to at Wikimedia Commons are left out too.
- **Storage is a plain file**, and holds the session cookie. Would help: a sealed value, as the
  app keeps its own sign-ins.

## Going places and playing

- **Nothing can be played or queued**, so there is no "play this" on a release that has come,
  nor a sample of a pick.
- **A plugin cannot open a page**, neither its own nor the app's. An artist opens in place of the
  page it was pressed on, with a button back; the app's Back leaves the page altogether. Picks
  from the library are left out, as their page in the app cannot be opened, and "sign in first"
  can only say where to go.
- **An artist's page in the app takes no albums that are not in the library**, so what is missing
  cannot stand beside what is there.
- **An address cannot be opened in the browser**, for eva-core's web page when a download has to
  be imported by hand.

## Knowing what is looked at

- **Nothing says a page was left**, or that the window is hidden. Instead: a page counts as
  looked at for ten minutes after it was last opened or used, and is read again only that long
  (one of downloads more slowly after that, until they are done).

## What a page can hold

- **A button does not say what the fields hold**, only Enter in each does. Instead: the sign-in
  asks for the name, then the password; there is no Sign in button.
- **Showing a page again empties what is being typed.** Instead: the page is left as it is while
  a reason for declining is typed.
- **No progress bar.** Instead: "42%" in a row's line.
- **No count on a sidebar entry**, for the requests an admin has to answer.
- **No question before something large.** Instead: "Get everything" puts two buttons in its place.
- **Buttons stand one to a line** outside a row, so a yes and a no are stacked.
- **A row has no picture**, for a cover or an artist.
- **No choice of a few**, for how adventurous Discover's picks are (not built for that reason).

## Smaller

- **A page's title and the plugin's name are the manifest's**, in one language, while
  `language_changed` lets the rest follow the app's.
- **The SDK does not pass on `Tile` and `SEARCH`**, so the plugin depends on `plugin-api` too.
