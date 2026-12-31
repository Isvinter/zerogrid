//! What `--liste` says of days that are not like others.

use super::*;

#[test]
fn a_tour_of_several_days_is_listed_with_its_end() {
    let home = Home::new();
    year(&home);
    let app = open(&home.path("kopie"));
    // Beside those of single days one from 3 to 5 August.
    let days = [3, 4, 5].map(|day| {
        let gpx = ride(day);
        let points = gpx.split_once("<trkseg>").unwrap().1;
        points.split_once("</trkseg>").unwrap().0.to_owned()
    });
    let gpx = format!(
        r#"<gpx version="1.1"><trk><name>Geheimtour</name><type>cycling</type><trkseg>{}</trkseg></trk></gpx>"#,
        days.concat()
    );
    app.import_gpx(&gpx, None).unwrap();
    drop(app);
    let o = home.review(&["--art", "outdoor", "--liste"]);
    succeeds(&o);
    let told = stdout(&o);
    let line = |begins: &str| {
        let mut lines = told.lines();
        let line = lines.find(|line| line.trim_start().starts_with(begins));
        line.unwrap_or_else(|| panic!("{begins}: {told}"))
            .to_owned()
    };
    let first = line("3. August");
    assert!(
        first.contains("km") && first.contains("(bis 5. August)"),
        "{told}"
    );
    assert!(!line("4. August").contains("(bis"), "{told}");
    assert!(!line("1  ").contains("(bis"), "{told}");
}
