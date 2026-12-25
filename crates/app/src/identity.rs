pub struct Identity {
    pub product_name: &'static str,
    pub app_id: &'static str,
}

pub const PREVIEW: bool = cfg!(feature = "preview");

pub const IDENTITY: Identity = if PREVIEW {
    Identity {
        product_name: "Tether Preview",
        app_id: "dev.arnab.tether.preview",
    }
} else {
    Identity {
        product_name: "Tether",
        app_id: "dev.arnab.tether",
    }
};

#[cfg(target_os = "linux")]
pub const EXECUTABLE_NAME: &str = if PREVIEW { "tether-preview" } else { "tether" };
