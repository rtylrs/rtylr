use std::collections::BTreeMap;

pub const METRICS: &[&str] = &["info", "blurhash", "average-color", "phash"];
pub const VIDEO_TYPES: &[&str] = &["video/mp4", "video/webm", "video/quicktime"];

pub fn presets() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("thumb", "w_150,h_150,c_fill,g_auto,r_6,f_auto,q_auto"),
        ("thumbnail", "w_150,h_150,c_fill,g_auto,r_6,f_auto,q_auto"),
        ("micro", "w_48,h_48,c_fill,g_auto,r_4,f_auto,q_auto:eco"),
        ("icon", "w_96,h_96,c_pad,b_transparent,f_auto,q_auto"),
        ("avatar", "w_200,h_200,c_fill,g_auto,r_max,f_auto,q_auto"),
        (
            "avatar-large",
            "w_512,h_512,c_fill,g_auto,r_max,f_auto,q_auto",
        ),
        ("card", "w_400,h_300,c_fill,g_auto,f_auto,q_auto"),
        ("card-2x", "w_800,h_600,c_fill,g_auto,f_auto,q_auto"),
        ("gallery", "w_1200,h_900,c_fill,g_auto,f_auto,q_auto"),
        (
            "gallery-thumb",
            "w_320,h_240,c_fill,g_auto,f_auto,q_auto:eco",
        ),
        ("hero", "w_1600,h_600,c_fill,g_auto,f_auto,q_auto"),
        ("hero-tall", "w_1600,h_900,c_fill,g_auto,f_auto,q_auto"),
        ("banner", "w_1920,h_640,c_fill,g_auto,f_auto,q_auto"),
        ("og", "w_1200,h_630,c_fill,g_auto,f_auto,q_auto"),
        ("story", "w_1080,h_1920,c_fill,g_auto,f_auto,q_auto"),
        ("email", "w_720,c_limit,f_auto,q_auto:eco"),
        ("email-hero", "w_1200,h_480,c_fill,g_auto,f_auto,q_auto:eco"),
        ("blur", "w_64,c_fit,e_blur:1000,f_auto,q_auto:low"),
        ("lqip", "w_32,c_fit,e_blur:1200,f_auto,q_auto:low"),
        ("placeholder", "w_48,c_fit,e_blur:1000,f_auto,q_auto:low"),
        ("square", "w_800,h_800,c_fill,g_auto,f_auto,q_auto"),
        ("product", "w_900,h_900,c_pad,b_ffffff,f_auto,q_auto"),
        (
            "product-thumb",
            "w_300,h_300,c_pad,b_ffffff,f_auto,q_auto:eco",
        ),
        ("product-card", "w_600,h_600,c_pad,b_ffffff,f_auto,q_auto"),
        ("pos", "w_640,h_640,c_pad,b_ffffff,f_auto,q_auto"),
        ("pos-thumb", "w_180,h_180,c_pad,b_ffffff,f_auto,q_auto:eco"),
        ("pos-detail", "w_1024,h_1024,c_pad,b_ffffff,f_auto,q_auto"),
        ("receipt", "w_512,c_fit,b_ffffff,f_auto,q_auto:eco"),
        ("logo", "w_512,c_limit,b_transparent,f_auto,q_auto"),
        ("favicon", "w_64,h_64,c_pad,b_transparent,f_auto,q_auto"),
    ])
}
