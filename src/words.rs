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
}

/// The words for a language tag (BCP 47). English is all there is so far.
pub fn words(_language: &str) -> &'static Words {
    &ENGLISH
}

/// `text` with its `{}` filled in.
pub fn fill(text: &str, with: impl std::fmt::Display) -> String {
    text.replacen("{}", &with.to_string(), 1)
}
