//! Site-wide constants (the Astro site's constants.ts).

pub struct Host {
    pub name: &'static str,
    /// Documentation only: the host zone lives in server/scheduler.toml; no page reads it.
    #[allow(dead_code)]
    pub timezone: &'static str,
}

/// The person being booked, shown on every booking card.
pub const HOST: Host = Host { name: "Christopher Caldwell", timezone: "America/Chicago" };

pub struct Features {
    pub text_reminders: bool,
}

pub const FEATURES: Features = Features { text_reminders: false };

pub struct Business {
    pub legal_name: &'static str,
    pub contact_email: &'static str,
    pub policies_effective: &'static str,
}

pub const BUSINESS: Business = Business {
    legal_name: "CRAFT CODE LLC",
    contact_email: "christopher@craftcode.solutions",
    policies_effective: "December 4, 2026",
};

/// The scheduler API; in production the same service serves it under /api.
pub const SCHEDULER_URL: &str = "/api";

/// The public origin, for canonical and Open Graph URLs.
pub const SITE_ORIGIN: &str = "https://calendar.craftcode.solutions";
