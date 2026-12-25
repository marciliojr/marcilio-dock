use zbus::proxy;

/// `showDesktop` no KWin não devolve resposta. Sem `no_reply` o clique
/// ficaria preso até o timeout do barramento.
#[proxy(
    interface = "org.kde.KWin",
    default_service = "org.kde.KWin",
    default_path = "/KWin"
)]
trait KWin {
    #[zbus(name = "showDesktop", no_reply)]
    fn show_desktop(&self, showing: bool) -> zbus::Result<()>;

    #[zbus(property, name = "showingDesktop")]
    fn showing_desktop(&self) -> zbus::Result<bool>;
}

pub fn toggle_show_desktop() -> Result<bool, zbus::Error> {
    zbus::block_on(async {
        let connection = zbus::Connection::session().await?;
        let proxy = KWinProxy::new(&connection).await?;
        let showing = proxy.showing_desktop().await?;
        let next = !showing;
        proxy.show_desktop(next).await?;
        Ok(next)
    })
}
