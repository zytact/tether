pub struct Identity {
    pub product_name: &'static str,
    pub app_id: &'static str,
    pub executable_name: &'static str,
}

pub const PREVIEW: bool = cfg!(feature = "preview");

pub const IDENTITY: Identity = if PREVIEW {
    Identity {
        product_name: "Tether Preview",
        app_id: "dev.arnab.tether.preview",
        executable_name: "tether-preview",
    }
} else {
    Identity {
        product_name: "Tether",
        app_id: "dev.arnab.tether",
        executable_name: "tether",
    }
};
