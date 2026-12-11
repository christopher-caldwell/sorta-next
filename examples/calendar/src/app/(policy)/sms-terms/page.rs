use sorta_next::prelude::*;

use crate::constants::BUSINESS;

pub async fn page() -> Page {
    let email = BUSINESS.contact_email;
    Page::new(
        "SMS Terms",
        rsx! {
            <h2>"The program"</h2>
            <p>"Craft Code appointment reminders, sent by " (BUSINESS.legal_name) ". If you opt in, you get a text reminding you of a call you booked at calendar.craftcode.solutions."</p>

            <h2>"How to opt in"</h2>
            <p>"When you book a call, enter your mobile number and check the box agreeing to text reminders. The box starts unchecked. Consent is not a condition of booking."</p>

            <h2>"Message frequency"</h2>
            <p>"1 message per booking."</p>

            <h2>"Cost"</h2>
            <p>"Message and data rates may apply, depending on your mobile plan."</p>

            <h2>"How to opt out"</h2>
            <p>"Reply " <strong>"STOP"</strong> " to any message. You’ll get one message confirming you’re opted out, and no more texts after that unless you opt in again when you book."</p>

            <h2>"Help"</h2>
            <p>"Reply " <strong>"HELP"</strong> " to any message, or email " <a href={ "mailto:" (email) }>(email)</a> "."</p>

            <h2>"Supported numbers"</h2>
            <p>"Texts go only to US and Canadian mobile numbers."</p>

            <h2>"Carriers"</h2>
            <p>"Carriers are not liable for delayed or undelivered messages."</p>

            <h2>"Privacy"</h2>
            <p>"No mobile information will be shared with third parties or affiliates for marketing or promotional purposes. See the " <a href="/privacy">"Privacy Policy"</a> "."</p>

            <h2>"Contact"</h2>
            <p>(BUSINESS.legal_name) ", " <a href={ "mailto:" (email) }>(email)</a></p>
        },
    )
    .description("The terms for Craft Code's appointment reminder texts.")
    .prerender()
}
