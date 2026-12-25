//! What the plugin says. The app shows a plugin's text as it is given, so another language is
//! another table here, picked by [`words`] when the app says which it shows.

macro_rules! words {
    ($($name:ident: $en:literal,)*) => {
        pub struct Words { $(pub $name: &'static str,)* }
        static ENGLISH: Words = Words { $($name: $en,)* };
    };
}

words! {
    // Account
    no_server: "Sign in to your server first",
    no_server_text: "In Settings > Library, sign in to eva-core's own address. It passes your music on from Navidrome, and this plugin talks to it at the same address.",
    not_eva: "This server is not eva-core",
    not_eva_text: "Nothing at {} answers as eva-core. Sign in to Marquee Player at eva-core's own address instead of Navidrome's: it passes your music on.",
    needs_setup: "eva-core is not set up yet",
    needs_setup_text: "Finish setting it up in its web page, then try again.",
    looking: "Looking for eva-core",
    signing_in: "Signing in",
    sign_in: "Sign in to eva-core",
    sign_in_note: "With the name and password you use for Navidrome. The password is sent to {} and not kept.",
    plain_http: "This address is not encrypted (http), so others on the network could read the password as it is sent.",
    user: "User name",
    user_hint: "Type it, then press Enter",
    password: "Password for {}",
    password_hint: "Type it, then press Enter to sign in",
    other_user: "Use another name",
    wrong_password: "eva-core did not accept that name and password.",
    too_many: "Too many attempts. Try again in {} seconds.",
    no_cookie: "eva-core accepted the sign-in but gave no session. A proxy in front of it may be taking its cookie away.",
    signed_in: "Signed in as {}",
    version: "eva-core {}",
    admin: "Admin",
    sign_out: "Sign out",
    session_over: "Your sign-in has ended. Sign in again.",
    not_kept: "Signed in, but the sign-in could not be saved. You will be asked again next time.",
    // Any page
    away: "eva-core is not answering",
    away_text: "It may be restarting after an update.",
    odd_answer: "eva-core's answer could not be read.",
    retry: "Try again",
    failed: "That did not work",
    old: "This eva-core is too old for this",
    old_text: "It has to be updated first.",
    gone: "That is no longer there.",
    signed_out: "Not signed in to eva-core",
    signed_out_text: "Open eva-core in the sidebar to sign in.",
    no_lidarr: "This eva-core has no Lidarr to get music with.",
    just_now: "just now",
    minutes_ago: "{} minutes ago",
    hours_ago: "{} hours ago",
    days_ago: "{} days ago",
    // Requests
    loading_requests: "Loading requests",
    to_answer: "To answer",
    nothing_to_answer: "Nobody is waiting for an answer.",
    your_requests: "Your requests",
    no_requests: "No requests",
    no_requests_text: "What you ask for shows here, and what became of it.",
    answered: "Answered",
    answered_by: "by {}",
    everything_by: "Everything by {}",
    asked: "asked {}",
    ask_again: "you can ask again in {} days",
    waiting: "Waiting",
    approved: "Approved",
    declined: "Declined",
    sending: "Sending",
    withdraw: "Withdraw",
    withdrawn: "Request withdrawn",
    approve: "Approve",
    approve_done: "Approved and sent to Lidarr",
    decline: "Decline",
    decline_done: "Request declined",
    reason: "Why not {}?",
    reason_hint: "Type a reason, then press Enter to decline",
    decline_plain: "Decline without a reason",
    decline_not: "Do not decline",
    // Downloads
    loading_downloads: "Loading downloads",
    no_downloads: "No downloads",
    no_downloads_text: "Music you asked for shows here once Lidarr looks for it.",
    held: "Waiting for someone",
    on_its_way: "On its way",
    searching: "Searching",
    not_found: "Not found",
    queued: "Queued",
    downloading: "Downloading",
    importing: "Importing",
    paused: "Paused",
    held_back: "Held back",
    download_failed: "Failed",
    needs_a_look: "Needs a look",
    minutes_left: "{} min left",
    import_there: "import it in eva-core's web page",
    searched: "last searched {}",
    search_again: "Search again",
    search_started: "Lidarr is searching again",
    // Artists
    beyond: "Artists beyond your library",
    back_to_search: "Back to the artists found",
    loading_artist: "Loading {}",
    in_library: "In your library",
    partly_here: "Partly here",
    albums: "Albums",
    eps: "EPs",
    singles: "Singles",
    others: "Live, compilations and more",
    show_all: "Show {} more",
    get: "Get",
    request: "Request",
    sent: "Sent",
    sent_to_lidarr: "Sent to Lidarr",
    request_made: "Requested. An admin has to approve it",
    get_all: "Get everything",
    request_all: "Request everything",
    really_get_all: "Lidarr will get all {} releases that are not here yet.",
    really_request_all: "This asks an admin for all {} releases that are not here yet.",
    yes_all: "Yes, all {}",
    no: "No",
    all_sent: "Everything was sent to Lidarr.",
    // Discover
    loading_picks: "Loading your picks",
    making_picks: "Finding new picks",
    no_picks: "No picks yet",
    no_picks_text: "They come from what you play. Play some music, or ask for picks now.",
    picks_failed: "The last search for picks failed: {}",
    picks_made: "Picked {}",
    new_picks: "Find new picks",
    because_of: "Because of {}",
    back_to_picks: "Back to the picks",
}

/// The words for a language tag (BCP 47). English is all there is so far.
pub fn words(_language: &str) -> &'static Words {
    &ENGLISH
}

/// `text` with its `{}` filled in.
pub fn fill(text: &str, with: impl std::fmt::Display) -> String {
    text.replacen("{}", &with.to_string(), 1)
}
