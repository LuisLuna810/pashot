//! Captura del escritorio completo mediante el portal `org.freedesktop.portal.Screenshot`.
use std::path::PathBuf;

/// Convierte una URI `file://` (con escapes %XX) en ruta local.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

const APP_ID: &str = "io.github.capturador";

/// Registra la app en el portal para que GNOME recuerde el permiso de captura.
/// Debe llamarse una vez, antes de cualquier otra petición al portal.
pub async fn register_host_app() -> anyhow::Result<()> {
    let id = ashpd::AppID::try_from(APP_ID)?;
    ashpd::register_host_app(id).await?;
    Ok(())
}

/// Pide al portal una captura no interactiva de todo el escritorio y devuelve la ruta del PNG.
pub async fn grab_full_desktop() -> anyhow::Result<PathBuf> {
    let shot = ashpd::desktop::screenshot::Screenshot::request()
        .interactive(false)
        .modal(false)
        .send()
        .await?
        .response()?;
    file_uri_to_path(shot.uri().as_str())
        .ok_or_else(|| anyhow::anyhow!("URI de captura inesperada: {}", shot.uri().as_str()))
}

/// Lanza la captura en el runtime tokio y entrega el resultado por canal (para el bucle de glib).
pub fn grab_blocking_on(rt: &tokio::runtime::Runtime) -> async_channel::Receiver<anyhow::Result<PathBuf>> {
    let (tx, rx) = async_channel::bounded(1);
    rt.spawn(async move {
        let _ = tx.send(with_timeout(PORTAL_TIMEOUT, grab_full_desktop()).await).await;
    });
    rx
}

/// Tiempo máximo de espera al portal antes de dar la captura por fallida.
pub const PORTAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Convierte una espera excesiva en error (para no dejar la app bloqueada esperando al portal).
pub async fn with_timeout<T>(
    limit: std::time::Duration,
    fut: impl std::future::Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    tokio::time::timeout(limit, fut)
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("el portal de capturas no respondió en {} s", limit.as_secs())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_request_times_out_with_error() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let res: anyhow::Result<()> = rt.block_on(with_timeout(
            std::time::Duration::from_millis(20),
            std::future::pending::<anyhow::Result<()>>(),
        ));
        assert!(res.unwrap_err().to_string().contains("no respondió"));
    }

    #[test]
    fn decodes_file_uri_with_escapes() {
        assert_eq!(
            file_uri_to_path("file:///home/luis/Im%C3%A1genes/Screenshot%20from%202026.png"),
            Some(PathBuf::from("/home/luis/Imágenes/Screenshot from 2026.png"))
        );
    }

    #[test]
    fn rejects_non_file_uri() {
        assert_eq!(file_uri_to_path("https://example.com/a.png"), None);
    }
}
