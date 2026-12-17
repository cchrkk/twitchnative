//! Interface language: English (source strings) and Italian.
//!
//! `tr("Settings")` returns the chosen language's text for an English source string; user content
//! (titles, channel names) is drawn with `text_raw`, never passed through here.

use std::sync::atomic::{AtomicU8, Ordering};

/// Languages offered in Settings, in order (code, native name).
pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("it", "Italiano")];

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(code: &str) {
    let i = LANGUAGES.iter().position(|(c, _)| *c == code).unwrap_or(0) as u8;
    LANG.store(i, Ordering::Relaxed);
}

pub fn current() -> &'static str {
    LANGUAGES[LANG.load(Ordering::Relaxed) as usize % LANGUAGES.len()].0
}

pub fn language_name(code: &str) -> &'static str {
    LANGUAGES.iter().find(|(c, _)| *c == code).map_or("English", |(_, n)| n)
}

/// English source -> Italian. Anything missing falls back to the English string as it is.
const IT: &[(&str, &str)] = &[
    ("Settings", "Impostazioni"),
    ("Search", "Cerca"),
    ("Home", "Home"),
    ("Following", "Seguiti"),
    ("Favorites", "Preferiti"),
    ("History", "Cronologia"),
    ("Browse", "Sfoglia"),
    ("Sign in", "Accedi"),
    ("Account", "Account"),
    ("Back", "Indietro"),
    ("Play", "Riproduci"),
    ("Pause", "Pausa"),
    ("Resume", "Riprendi"),
    ("Live", "In diretta"),
    ("Offline", "Offline"),
    ("Offline now", "Non in diretta"),
    ("Followers", "Follower"),
    ("Follow", "Segui"),
    ("Unfollow", "Non seguire più"),
    ("Following…", "Segui…"),
    ("Add to Favorites", "Aggiungi ai preferiti"),
    ("Remove from Favorites", "Rimuovi dai preferiti"),
    ("Open channel", "Apri canale"),
    ("Share", "Condividi"),
    ("Watch on Twitch", "Apri su Twitch"),
    ("Chat", "Chat"),
    ("Show chat", "Mostra chat"),
    ("Hide chat", "Nascondi chat"),
    ("Quality", "Qualità"),
    ("Auto", "Auto"),
    ("Playback", "Riproduzione"),
    ("Interface", "Interfaccia"),
    ("Content", "Contenuti"),
    ("Remote control", "Telecomando"),
    ("Account & about", "Account e info"),
    ("Live chat", "Chat live"),
    ("Language", "Lingua"),
    ("Accent colour", "Colore principale"),
    ("Card size", "Dimensione schede"),
    ("Titles under thumbnails", "Titoli sotto le anteprime"),
    ("OLED black background", "Sfondo nero OLED"),
    ("Clock on pages", "Orologio nelle pagine"),
    ("Start page", "Pagina iniziale"),
    ("Open sidebar from the left edge", "Apri la barra laterale dal bordo sinistro"),
    ("Card menu", "Menu scheda"),
    ("On", "Sì"),
    ("Off", "No"),
    ("Quality ceiling", "Qualità massima"),
    ("Ads skipped notice", "Avviso pubblicità saltata"),
    ("Resume past broadcasts", "Riprendi le dirette passate"),
    ("Show chat by default", "Mostra la chat all'avvio"),
    ("Chat layout", "Disposizione chat"),
    ("Over the video", "Sopra il video"),
    ("Beside the video", "A fianco del video"),
    ("Chat position", "Posizione chat"),
    ("Right", "Destra"),
    ("Left", "Sinistra"),
    ("Chat size", "Dimensione chat"),
    ("Small", "Piccola"),
    ("Medium", "Media"),
    ("Large", "Grande"),
    ("Chat background opacity", "Opacità sfondo chat"),
    ("Timestamps in chat", "Orario nei messaggi"),
    ("Badges in chat", "Badge nella chat"),
    ("Emotes in chat", "Emote nella chat"),
    ("Timestamps", "Orario"),
    ("Badges", "Badge"),
    ("Emotes", "Emote"),
    ("Sign in to Twitch", "Accedi a Twitch"),
    ("Sign out", "Esci"),
    ("Signed in as {}", "Connesso come {}"),
    ("Version", "Versione"),
    ("Check for updates", "Controlla aggiornamenti"),
    ("Credits and licences", "Crediti e licenze"),
    ("Use without an account", "Usa senza account"),
    ("Waiting for you to approve…", "In attesa di conferma…"),
    ("Getting a code…", "Richiesta del codice…"),
    ("Sign-in didn't work.", "Accesso non riuscito."),
    ("Press OK to try again.", "Premi OK per riprovare."),
    ("On your phone or computer, go to", "Sul telefono o sul PC vai su"),
    ("Enter this code", "Inserisci questo codice"),
    ("Or scan the code with your phone", "Oppure inquadra il codice col telefono"),
    ("Sign in to follow channels, chat and more.", "Accedi per seguire i canali, scrivere in chat e altro."),
    ("Sign in to see the channels you follow.", "Accedi per vedere i canali che segui."),
    ("No favorites yet", "Ancora nessun preferito"),
    ("Hold OK on a channel card and choose Add to Favorites.", "Tieni premuto OK su un canale e scegli Aggiungi ai preferiti."),
    ("Nothing watched yet", "Non hai ancora guardato niente"),
    ("What you watch shows up here, with resume positions.", "Quello che guardi compare qui, con il punto da cui riprendere."),
    ("Couldn't load this page", "Impossibile caricare questa pagina"),
    ("Press OK on the section to retry.", "Premi OK sulla sezione per riprovare."),
    ("Loading…", "Caricamento…"),
    ("Type a channel, game or video", "Cerca un canale, un gioco o un video"),
    ("Recent searches", "Ricerche recenti"),
    ("Suggestions", "Suggerimenti"),
    ("Clear", "Cancella"),
    ("Search results for \u{201C}{}\u{201D}", "Risultati per \u{201C}{}\u{201D}"),
    ("Live channels", "Canali in diretta"),
    ("Live now", "In diretta ora"),
    ("Channels", "Canali"),
    ("Categories", "Categorie"),
    ("Videos", "Video"),
    ("Past broadcasts", "Dirette passate"),
    ("Clips", "Clip"),
    ("Top categories", "Categorie principali"),
    ("Followed live", "Seguiti in diretta"),
    ("Continue watching", "Continua a guardare"),
    ("All favorites", "Tutti i preferiti"),
    ("Offline channels", "Canali offline"),
    ("Recommended channels", "Canali consigliati"),
    ("Ad break skipped", "Pubblicità saltata"),
    ("Quality: {}", "Qualità: {}"),
    ("Stream ended", "La diretta è terminata"),
    ("This video could not be played.", "Impossibile riprodurre questo video."),
    ("This stream is offline.", "Questo canale non è in diretta."),
    ("Reload", "Ricarica"),
    ("Back to the stream", "Torna alla diretta"),
    ("Send message…", "Scrivi un messaggio…"),
    ("Send", "Invia"),
    ("Chat is read-only", "La chat è in sola lettura"),
    ("Type a message", "Scrivi un messaggio"),
    ("Connected", "Connesso"),
    ("Connecting…", "Connessione…"),
    ("Reconnecting…", "Riconnessione…"),
    ("Skip muted part", "Salta parte muta"),
    ("Muted part", "Parte muta"),
    ("Speed", "Velocità"),
    ("Sleep timer", "Timer di spegnimento"),
    ("No timer", "Nessun timer"),
    ("Watch later", "Guarda dopo"),
    ("Rewind", "Riavvolgi"),
    ("Player options", "Opzioni player"),
    ("Refresh", "Aggiorna"),
    ("Refresh page", "Ricarica pagina"),
    ("Show", "Mostra"),
    ("Hide", "Nascondi"),
    ("Yes", "Sì"),
    ("No", "No"),
    ("Viewers", "Spettatori"),
    ("Category", "Categoria"),
    ("Results for \u{201C}{}\u{201D}", "Risultati per \u{201C}{}\u{201D}"),
    ("Sign in to mark favorites, follow channels and chat.", "Accedi per preferiti, follow e chat."),
    ("Sign in to follow channels", "Accedi per seguire i canali"),
    ("Sign in to save favorites and follow channels.", "Accedi per salvare preferiti e seguire i canali."),
    ("Connected as {}", "Connesso come {}"),
    ("Signed out", "Disconnesso"),
    ("Signed out.", "Accesso effettuato."),
    ("Sign out?", "Uscire dall'account?"),
    ("Confirm", "Conferma"),
    ("Cancel", "Annulla"),
    ("Added to Favorites", "Aggiunto ai preferiti"),
    ("Removed from Favorites", "Rimosso dai preferiti"),
    ("Now following", "Ora segui il canale"),
    ("Unfollowed", "Non segui più il canale"),
    ("Sign in to follow channels and save favorites.", "Accedi per seguire canali e salvare preferiti."),
    ("Only live favorites", "Solo preferiti in diretta"),
    ("Show offline favorites", "Mostra preferiti offline"),
    ("Clear watch history", "Cancella cronologia"),
    ("Watch history cleared", "Cronologia cancellata"),
    ("Search settings", "Cerca impostazioni"),
    ("No settings found", "Nessuna impostazione trovata"),
    ("Appearance", "Aspetto"),
    ("Autoplay previews", "Anteprime automatiche"),
    ("Low latency", "Bassa latenza"),
    ("Video", "Video"),
    ("About", "Informazioni"),
    ("General", "Generali"),
    ("Try another search", "Prova un'altra ricerca"),
    ("No results", "Nessun risultato"),
    ("Twitch on your TV, without ads.", "Twitch sulla TV, senza pubblicità."),
    ("Twitch Native", "Twitch Native"),
    ("Watch", "Guarda"),
    ("Open", "Apri"),
    ("Select", "Seleziona"),
    ("Close", "Chiudi"),
    ("Remove", "Rimuovi"),
    ("Remove from history", "Rimuovi dalla cronologia"),
    ("Set as favorite", "Aggiungi ai preferiti"),
    ("Unset favorite", "Togli dai preferiti"),
    ("This channel", "Questo canale"),
    ("Player", "Player"),
    ("Dismiss", "Chiudi"),
    ("OK", "OK"),
    ("Purple", "Viola"),
    ("Red", "Rosso"),
    ("Blue", "Blu"),
    ("Green", "Verde"),
    ("Orange", "Arancione"),
    ("Pink", "Rosa"),
    ("Clear search history", "Cancella cronologia ricerche"),
    ("Search history cleared", "Cronologia ricerche cancellata"),
    ("3 per row", "3 per riga"),
    ("4 per row", "4 per riga"),
    ("5 per row", "5 per riga"),
    ("No followed channels yet", "Ancora nessun canale seguito"),
    ("Open a channel and press Follow to see it here.", "Apri un canale e premi Segui per vederlo qui."),
    ("No live channels here right now", "Nessun canale in diretta qui ora"),
    ("Try another category.", "Prova un'altra categoria."),
    ("No favorites live now", "Nessun preferito in diretta ora"),
    ("Check back later, or turn off Only live favorites in Settings.", "Riprova più tardi o disattiva Solo preferiti in diretta nelle Impostazioni."),
    ("This channel has no live stream, past broadcasts or clips.", "Questo canale non ha dirette, dirette passate o clip."),
    ("Nothing here yet", "Ancora niente qui"),
    ("Del", "Canc"),
    ("Space", "Spazio"),
    ("Options", "Opzioni"),
    ("Video ended", "Video terminato"),
    ("Press OK to reload. BACK returns.", "Premi OK per ricaricare. BACK torna indietro."),
    ("Press OK to replay. BACK returns.", "Premi OK per rivederlo. BACK torna indietro."),
    ("Press OK to try again. BACK returns.", "Premi OK per riprovare. BACK torna indietro."),
    ("No messages yet", "Ancora nessun messaggio"),
    ("Nothing here", "Niente qui"),
    ("Couldn't update the follow", "Impossibile aggiornare il follow"),
    ("Sleep timer: paused", "Timer: in pausa"),
    ("Sleep timer: {} min", "Timer: {} min"),
    ("Muted part skipped", "Parte muta saltata"),
    ("Over or beside the video", "Sopra o a fianco del video"),
    ("Source", "Originale"),
    ("Starting stream…", "Avvio della diretta…"),
    ("Skipping ads…", "Salto della pubblicità…"),
    ("Left / Right moves between the panes  \u{00B7}  OK changes an option  \u{00B7}  BACK returns", "Sinistra / Destra sposta tra i riquadri  \u{00B7}  OK cambia un'opzione  \u{00B7}  BACK torna indietro"),
    ("OK selects  \u{00B7}  BACK returns", "OK seleziona  \u{00B7}  BACK torna indietro"),
    ("OK changes  \u{00B7}  BACK returns", "OK cambia  \u{00B7}  BACK torna indietro"),
    ("OK selects  \u{00B7}  BACK closes", "OK seleziona  \u{00B7}  BACK chiude"),
    ("Scan the code with your phone, or open the link in a browser.", "Inquadra il codice col telefono o apri il link nel browser."),
    ("BACK closes this screen.", "BACK chiude questa schermata."),
    ("Search suggestions", "Suggerimenti di ricerca"),
    ("Sidebar", "Barra laterale"),
    ("Picture-in-picture while browsing", "Picture-in-picture navigando nei menu"),
    ("Chat vertical position", "Posizione verticale chat"),
    ("Top", "In alto"),
    ("Bottom", "In basso"),
    ("Chat panel height", "Altezza pannello chat"),
    ("Full", "Intera"),
    ("Chat background", "Sfondo chat"),
    ("Dark", "Scuro"),
    ("Black", "Nero"),
    ("Accent", "Accento"),
    ("Write", "Scrivi"),
    ("Write in chat", "Scrivi in chat"),
    ("Write in chat…", "Scrivi in chat…"),
    ("Write a message…", "Scrivi un messaggio…"),
    ("Sign in to write in chat", "Accedi per scrivere in chat"),
    ("Chat replay is read-only", "Il replay della chat è in sola lettura"),
    ("Couldn't send the message", "Impossibile inviare il messaggio"),
    ("Now playing", "In riproduzione"),
    ("OK types  \u{00B7}  BACK cancels", "OK scrive  \u{00B7}  BACK annulla"),
    ("Live preview", "Anteprima dal vivo"),
    ("Changes are shown live.", "Le modifiche si vedono in tempo reale."),
    ("Nice stream!", "Bella diretta!"),
    ("This is how chat looks.", "Ecco come appare la chat."),
    ("Single line at the bottom", "Riga unica in basso"),
    ("Chat settings", "Impostazioni chat"),
    ("Pause chat", "Pausa chat"),
    ("Paused", "In pausa"),
    ("Follow raids", "Segui i raid"),
    ("Raid from {}", "Raid da {}"),
    ("Changes apply live", "Le modifiche si applicano in diretta"),
    ("OK changes  \u{00B7}  BACK closes", "OK cambia  \u{00B7}  BACK chiude"),
    ("OK changes  \u{00B7}  Left / Right adjusts  \u{00B7}  BACK closes", "OK cambia  \u{00B7}  Sinistra / Destra regola  \u{00B7}  BACK chiude"),
];

/// Translates an English interface string to the current language (or returns it unchanged).
pub fn tr(s: &str) -> &str {
    if LANG.load(Ordering::Relaxed) == 0 {
        return s;
    }
    for (en, it) in IT {
        if *en == s {
            return it;
        }
    }
    s
}

/// `tr` with `{}` placeholders filled in order.
pub fn trf(s: &str, args: &[&str]) -> String {
    let mut out = tr(s).to_string();
    for a in args {
        out = out.replacen("{}", a, 1);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn italian_table_has_no_duplicate_sources_and_round_trips() {
        let mut seen = std::collections::HashSet::new();
        for (en, it) in super::IT {
            assert!(seen.insert(*en), "duplicate source string: {en}");
            assert!(!it.is_empty(), "empty translation for {en}");
        }
        super::set("it");
        assert_eq!(super::tr("Settings"), "Impostazioni");
        assert_eq!(super::tr("not a known string"), "not a known string");
        assert_eq!(super::trf("Signed in as {}", &["viewer"]), "Connesso come viewer");
        super::set("en");
        assert_eq!(super::tr("Settings"), "Settings");
    }
}
