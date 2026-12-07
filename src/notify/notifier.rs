/// Tells the user something happened while they weren't looking. A trait at the
/// boundary to the desktop, so the app can run with a silent one in tests.
pub trait Notifier {
    fn notify(&self, title: &str, body: &str);
}
