use crate::fl;

pub fn colour_name(id: &str) -> String {
    match id {
        "black" => fl!("background-color-black"),
        "white" => fl!("background-color-white"),
        "graphite" => fl!("background-color-graphite"),
        "red" => fl!("background-color-red"),
        "orange" => fl!("background-color-orange"),
        "yellow" => fl!("background-color-yellow"),
        "green" => fl!("background-color-green"),
        "blue" => fl!("background-color-blue"),
        "purple" => fl!("background-color-purple"),
        "blush" => fl!("background-color-blush"),
        "mint" => fl!("background-color-mint"),
        "sky" => fl!("background-color-sky"),
        "lavender" => fl!("background-color-lavender"),
        "peach" => fl!("background-color-peach"),
        "sage" => fl!("background-color-sage"),
        "sand" => fl!("background-color-sand"),
        _ => fl!("background-color-custom"),
    }
}

pub fn gradient_name(id: &str) -> String {
    match id {
        "violet" => fl!("background-gradient-violet"),
        "jade" => fl!("background-gradient-jade"),
        "magenta" => fl!("background-gradient-magenta"),
        "sky" => fl!("background-gradient-sky"),
        "sunset" => fl!("background-gradient-sunset"),
        "rose" => fl!("background-gradient-rose"),
        "orchid" => fl!("background-gradient-orchid"),
        "ocean" => fl!("background-gradient-ocean"),
        "periwinkle" => fl!("background-gradient-periwinkle"),
        "crimson" => fl!("background-gradient-crimson"),
        "sandstone" => fl!("background-gradient-sandstone"),
        "dusk" => fl!("background-gradient-dusk"),
        "steel" => fl!("background-gradient-steel"),
        "azure" => fl!("background-gradient-azure"),
        "mist" => fl!("background-gradient-mist"),
        "graphite" => fl!("background-gradient-graphite"),
        "indigo" => fl!("background-gradient-indigo"),
        "charcoal" => fl!("background-gradient-charcoal"),
        "amber" => fl!("background-gradient-amber"),
        "forest" => fl!("background-gradient-forest"),
        "silver" => fl!("background-gradient-silver"),
        "glacier" => fl!("background-gradient-glacier"),
        "ruby" => fl!("background-gradient-ruby"),
        _ => fl!("background-gradient-gold"),
    }
}
