//! Small words, which are no name and no thing, also with a capital at the beginning of a
//! sentence.

const SMALL: &str = "\
    ab abends aber alle allen aller alles als am an andere anderer anfangs ans anschließend auch \
    auf aus außer außerdem bald bei beide beim bereits bevor bis bisher da dabei dafür daheim daher \
    damit danach dann daran darauf darum das dass davor dazu dein dem den denn der deren des \
    deshalb dessen dich die dies diese diesem diesen dieser dieses dir doch dort draußen du durch \
    eher ein eine einem einen einer eines einige einiger einmal endlich entlang er erst es etwas \
    euer fast früh früher für ganz ganze ganzen gar gegen gerade gestern gleich habe haben hat hatte hatten \
    heute hier hinter hinterher ich ihm ihn ihnen ihr ihre ihrem ihren ihrer im immer in innen \
    ins irgendwann irgendwo ist jede jedem jeden jeder jedes jemand jene jener jetzt kaum kein \
    keine keiner lange leider mal man manche mancher manchmal mehr mein meine meiner meist mir mit \
    mittags morgens nach nachdem nachher nachmittags nachts neben nebenher nein nie niemand noch \
    nun nur ob oben obwohl oder oft ohne plötzlich schließlich schon sehr sein seine seiner seit \
    seitdem selbst sich sie sind so sogar solche solcher sonst später statt tagsüber trotz trotzdem \
    über überall um und uns unser unsere unserer unten unter unterwegs viel viele vieler vom von \
    vor vorher vormittags wann war waren warum was weder wegen weil weiter welche welcher wenig \
    wenige weniger wenn wer wie wieder wir wird wo wohin wurde wurden während zu zuerst zuletzt zum zur zurück \
    zusammen zuvor zwischen";

pub(super) fn is_small(word: &str) -> bool {
    let lower = word.to_lowercase();
    SMALL.split_whitespace().any(|small| small == lower)
}
