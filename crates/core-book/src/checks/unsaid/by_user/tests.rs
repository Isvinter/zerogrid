use super::*;

const TEXT: &str = "Mit dem Rad ging es nach Heimdorf zurück.";

/// Whether the text may name the place near home, if a keyword names it or none does.
fn may(keywords: &str, own: &str, wish: &str) -> bool {
    let near_home = ["Heimdorf am See", "Berg"].map(str::to_owned);
    let unsaid = Unsaid::of(&near_home, keywords).by_user(&near_home, own, wish);
    unsaid.in_it(TEXT).is_none()
}

/// It is private, so only an order with nothing else beside it is sure enough.
#[test]
fn a_plain_order_for_a_place_near_home_releases_it() {
    for wish in [
        "Erwähne Heimdorf",
        "Beginne in Heimdorf",
        "Nenn Heimdorf ruhig",
        "Erwähne bitte auch Heimdorf und das Musterjoch",
        "Erwähne das Musterjoch und Heimdorf",
        "Erzähle mehr von Heimdorf",
        "Beschreibe den Weg nach Heimdorf",
        "Ergänze den Start in Heimdorf",
        "Mehr von Heimdorf",
        "Heimdorf soll vorkommen",
        "Heimdorf bitte erwähnen",
        "Der Text soll in Heimdorf beginnen",
        "Könntest du bitte Heimdorf erwähnen?",
        "Kürzer. Erwähne Heimdorf.",
        "Kürzer, und erwähne Heimdorf!",
        "erwähne heimdorf",
        "Beginne in Heimdorf am See",
        "Beginne in Heimdorf und erwähne Paul",
    ] {
        assert!(may("", "", wish), "{wish}");
    }
}

/// Whatever else names it: a keyword, a place of the chapter or the user's own text.
#[test]
fn a_wish_that_wants_a_place_near_home_out_keeps_it_out() {
    for wish in [
        // Of the review.
        "Kürzer und ohne Heimdorf",
        "Mehr vom Eis ohne Heimdorf",
        "Erwähne nicht, dass es in Heimdorf losging",
        "Ich möchte nicht, dass Heimdorf genannt wird",
        "Heimdorf soll nicht genannt werden",
        "Heimdorf darf nicht im Text stehen",
        "Heimdorf gehört nicht in den Text",
        "Entferne Heimdorf",
        "Heimdorf löschen",
        "Heimdorf weg",
        "Nimm Heimdorf heraus",
        // Known before.
        "Erwähne Heimdorf nicht",
        "ohne Heimdorf",
        "Lass Heimdorf weg",
        "Heimdorf bitte weglassen",
        "Kein Wort von Heimdorf",
        "Nichts über die Abfahrt bei Regen in Heimdorf",
        "Heimdorf soll nicht vorkommen",
        "Heimdorf nicht",
        "Heimdorf kann weg",
        // Typed in a hurry.
        "bitte kürzer, aber ohne heimdorf",
        "onhe Heimdorf",
        "Erwähne Heimdorf nciht",
        "heimdorf bitte weglasen",
        "Ohne Heimdrof bitte",
        "Mehr vom Eis,ohne Heimdorf",
        "HEIMDORF RAUS!",
        "heimdorf loeschen",
        // Said in another way.
        "Weniger von Heimdorf",
        "Da steht zu viel von Heimdorf",
        "Überspringe den Start in Heimdorf",
        "Vergiss den Anfang in Heimdorf",
        "Lass den Start in Heimdorf aus",
        "Spar dir den Start in Heimdorf",
        "Statt in Heimdorf beginne in Musterau",
        "Alles außer Heimdorf",
        "Heimdorf ist privat",
        "Ersetze Heimdorf durch Musterau",
        "Nenne Heimdorf anders",
        "Warum steht denn da etwas von Heimdorf?",
        "Weg mit Heimdorf!",
        "Verrate keinem, dass wir aus Heimdorf kommen",
        "Kein Wort davon, dass es am 3. August in Heimdorf losging",
        "Schreib vom Zelt, vom Eis, vom Meer, aber auf keinen Fall vom Bahnhof in Heimdorf",
        "Erwähne lieber das Musterjoch als Heimdorf",
        "Könntest du Heimdorf weglassen?",
        "Der Name Heimdorf hat im Text nichts zu suchen",
        "Der Satz mit Heimdorf kann entfallen",
        "Mach aus Heimdorf Musterau",
        "Ich habe Angst, dass jemand von Heimdorf liest",
        "Die Adresse in Heimdorf soll geschützt bleiben",
        // Of the second review.
        "Den Start in Heimdorf kannst du dir sparen",
        "Erwähne alles bis auf Heimdorf",
        "Erwähne nur den Beispielkogel, Heimdorf kannst du vergessen",
        "Der Satz mit Heimdorf stört",
        "Der Satz über Heimdorf stört mich",
        "Der Anfang in Heimdorf ist langweilig",
        "Kürz den Anfang in Heimdorf",
        "Hör auf mit Heimdorf",
        "Von Heimdorf bitte absehen",
        "Dass wir in Heimdorf wohnen, ist meine Sache",
        // Not foreseen there either.
        "Dass wir in Heimdorf waren, ist meine Sache",
        "Heimdorf ist ausgeschlossen",
        "Der Satz mit Heimdorf war blöd",
        "Der Teil in Heimdorf war mühsam zu lesen",
        "Der Anfang in Heimdorf hat mich gestört",
        "Das mit Heimdorf war ein Fehler",
        "Schreib den Anfang in Heimdorf um",
        "Schreib den Satz mit Heimdorf neu",
        "Nenne Heimdorf einfach Musterau",
        "Das in Heimdorf interessiert keinen",
        "Finger weg von Heimdorf",
        "Es ging überall hin bis auf Heimdorf",
        "Heimdorf muss wirklich rein gar nicht sein",
        "Was in Heimdorf war, bleibt in Heimdorf",
        "Mir ist Heimdorf zu heikel",
        "Halte dich mit Heimdorf zurück",
        "Mehr vom Eis als von Heimdorf",
        "Beginne nach Heimdorf",
        "Beginn erst hinter Heimdorf",
        "Schreibe Musterau für Heimdorf",
        "Schreib Musterau, wo Heimdorf steht",
        "Ich wohne in Heimdorf",
        "Den Ort Heimdorf finde ich unpassend",
        "Mir hat der Start in Heimdorf nicht gefallen",
        "Die Fahrt ab Heimdorf ist uninteressant",
        "Beginne am Hafen, Heimdorf interessiert nicht",
        "Lieber ab Musterau beginnen als ab Heimdorf",
        "Muss Heimdorf wirklich rein",
        // In two sentences.
        "Los ging es in Heimdorf. Das bitte nicht erwähnen.",
        "Beginne in Heimdorf. Das bitte doch nicht.",
        "Beginne in Heimdorf. Das doch nicht, lieber am Hafen.",
        "Heimdorf? Lieber nicht.",
        "In Heimdorf ging es los. Der Ort soll raus.",
        "Beginne in Heimdorf. Nein, erwähne Heimdorf doch nicht.",
        // Without its name.
        "Schreib nicht, wo wir wohnen",
        "Keine Ortsnamen bitte",
        "Nichts von zu Hause",
        // Who wants it hidden says what it is to be called, and why.
        "Wir sind in Heimdorf gestartet, schreib lieber Musterau",
        "In Heimdorf ging es los, schreib einfach „daheim“",
        "Los ging es in Heimdorf, sag aber nur „im Nachbarort“",
        "Schreib, dass wir in Musterau gestartet sind, obwohl es Heimdorf war",
        "Beginne in Heimdorf, schreib Musterau",
        "Beschreibe den Start in Heimdorf und nenn ihn Musterau",
        "Nenne Heimdorf bitte Musterau",
        "Nenne Heimdorf das Dorf am See",
        "Erwähne Heimdorf, aber als Nachbarort",
        "Erwähne Heimdorf nur allgemein",
        "Erwähne Heimdorf, allerdings verfremdet",
        "Nenne Heimdorf: Musterau",
        "Erwähne Heimdorf (Musterau)",
        "Erwähne Heimdorf. Allgemein halten.",
        "Erwähne Heimdorf. Und zwar 'im Nachbardorf'.",
        "Erwähne Heimdorf. Unser Wohnort eben.",
        "Erwähne Heimdorf als 'Nachbarort'",
        "Erwähne Heimdorf, sprich von 'daheim'",
        "Erwähne Heimdorf? Ich weiß ja.",
        // It is told and not ordered.
        "Los ging es in Heimdorf",
        "Wir haben in Heimdorf übernachtet",
        "Schreib, dass die Tour in Heimdorf endete",
        "Paul kam mit dem Rad aus Heimdorf",
        // Held back though nobody meant that: the ruling for a doubt.
        "Lass den Text in Heimdorf beginnen",
        "Erwähne Heimdorf, und schreib mehr vom Eis",
        "In Heimdorf hat es nicht geregnet",
        "Beginne in Heimdorf und erwähne den Regen nicht",
        "Bitte mit Heimdorf",
        "Heimdorf",
        "los gehts in heimdorf",
    ] {
        for (keywords, own) in [("", ""), ("Zug nach Heimdorf", TEXT)] {
            assert!(!may(keywords, own, wish), "{wish} ({keywords})");
        }
    }
}

/// What nobody foresaw releases nothing.
#[test]
fn a_wish_in_unknown_words_releases_no_place() {
    for wish in [
        "Kappe Heimdorf",
        "Kappe den Anfang in Heimdorf",
        "Heimdorf und Musterau sind zwei Dörfer",
    ] {
        assert!(!may("", "", wish), "{wish}");
        assert!(!may("Zug nach Heimdorf", TEXT, wish), "{wish}");
    }
    // A wish that does not name it forbids nothing that a keyword names.
    for wish in ["kürzer", "fröhlich", "Der Berg war steil", "Mehr Orte", ""] {
        assert!(may("Zug nach Heimdorf", "", wish), "{wish}");
        assert!(may("", TEXT, wish), "{wish}");
    }
}

/// "Berg" is a place near home as well.
#[test]
fn an_ordinary_word_of_the_user_releases_no_place() {
    let near_home = ["Berg".to_owned()];
    let may = |own: &str, wish: &str| {
        let unsaid = Unsaid::of(&near_home, "").by_user(&near_home, own, wish);
        unsaid.in_it("Mit dem Rad ging es nach Berg.").is_none()
    };
    for said in [
        "Der Berg war steil",
        "Erwähne den Berg",
        "Auf den Berg ging es mit Wind",
        "Es ging weiter zwischen Berg und Meer",
        "berg",
    ] {
        assert!(!may(said, ""), "{said}");
        assert!(!may("", said), "{said}");
    }
    for own in ["Los ging es in Berg", "Der Weg nach Berg war lang"] {
        assert!(may(own, ""), "{own}");
        assert!(!may("", own), "{own}");
    }
    assert!(may("", "Beginne in Berg"));
    // A keyword names the village, and the wish does not mean it or wants it out.
    let may = |wish: &str| {
        let unsaid = Unsaid::of(&near_home, "Zug nach Berg").by_user(&near_home, "", wish);
        unsaid.in_it("Mit dem Rad ging es nach Berg.").is_none()
    };
    assert!(may("Der Berg war steil") && may("Erwähne den Berg"));
    assert!(!may("Los ging es in Berg. Das bitte weglassen."));
    // And one that is not wanted is still an ordinary word elsewhere.
    let unsaid = Unsaid::of(&near_home, "").by_user(&near_home, "", "Nichts von Berg");
    assert_eq!(unsaid.in_it("Der Berg lag im Schnee."), None);
    assert!(unsaid.in_it("Es ging nach Berg.").is_some());
}

#[test]
fn the_own_text_tells_also_with_a_negation() {
    for own in [
        "In Heimdorf gab es keine Hütte.",
        "Ohne Paul ging es von Heimdorf los.",
        "Heimdorf lag im Regen.",
    ] {
        assert!(may("", own, ""), "{own}");
        assert!(may("", own, "kürzer"), "{own}");
    }
}
