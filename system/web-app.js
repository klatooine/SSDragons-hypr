// Settings of Firefox for the web pages of Settings, Applications. drg puts them in the profile
// of each one; your own Firefox does not get them.

// Reads the style that hides the browser: web-app.css.
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);
// Protected music and films. Firefox downloads Widevine the first time.
user_pref("media.eme.enabled", true);
// It always opens on its page, and no other comes along.
user_pref("browser.startup.page", 0);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("startup.homepage_welcome_url", "");
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.preonboarding.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
// Without the page that tells about the data sent to Mozilla, because none is sent.
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("datareporting.healthreport.uploadEnabled", false);
