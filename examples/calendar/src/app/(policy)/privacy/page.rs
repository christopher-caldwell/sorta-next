use sorta_next::prelude::*;

use crate::constants::BUSINESS;

pub async fn page() -> Page {
    let email = BUSINESS.contact_email;
    Page::new(
        "Privacy Policy",
        rsx! {
            <p>(BUSINESS.legal_name) " (“Craft Code”, “we”) runs the booking pages at calendar.craftcode.solutions. This policy covers what we collect when you book a call here and what we do with it."</p>

            <h2>"What we collect"</h2>
            <ul>
                <li>"The details you enter: your name, email address, time zone, and any notes, plus the call and time you pick."</li>
                <li>"The email addresses of any guests you add to the call. We use them only to put those people on the calendar invitation."</li>
                <li>"Your mobile number, only if you check the box to get a text reminder."</li>
                <li>"Basic request logs, such as IP addresses, which our hosting provider may keep for security and troubleshooting."</li>
            </ul>
            <p>"These pages use no cookies, analytics, or ad trackers."</p>

            <h2>"How we use it"</h2>
            <ul>
                <li>"To schedule your call. It goes on our Google Calendar, which sends you an invitation with a Google Meet link."</li>
                <li>"To email you a confirmation, a reminder before the call, and links to reschedule or cancel."</li>
                <li>"If you opted in, to text you a reminder before the call."</li>
                <li>"To prepare for the call and follow up on what we discussed."</li>
            </ul>

            <h2>"Who we share it with"</h2>
            <p>"Only the providers that run this booking service for us: Google (Calendar, Meet, and Gmail), Railway (hosting), and Twilio (text messages). They handle it on our behalf. We don’t sell your information."</p>

            <h2>"Text messages"</h2>
            <p>
                <strong>"No mobile information will be shared with third parties or affiliates for marketing or promotional purposes. The sharing described above excludes text messaging originator opt-in data and consent; this information will not be shared with any third parties."</strong>
            </p>
            <p>"If you opt in, you get appointment reminders: 1 message per booking. Message and data rates may apply. Reply STOP to opt out or HELP for help. See the " <a href="/sms-terms">"SMS Terms"</a> " for details."</p>

            <h2>"How long we keep it"</h2>
            <p>"We keep booking details for our records. Email " <a href={ "mailto:" (email) }>(email)</a> " to see, correct, or delete what we hold about you, and we will, unless the law requires us to keep it."</p>

            <h2>"Changes"</h2>
            <p>"If this policy changes, the new version will be posted here with a new effective date."</p>

            <h2>"Contact"</h2>
            <p>(BUSINESS.legal_name) ", " <a href={ "mailto:" (email) }>(email)</a></p>
        },
    )
    .description("What Craft Code collects when you book a call, and what it does with it.")
    .prerender()
}
