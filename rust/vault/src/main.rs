use akv_server::{Server, Vault, directory, port};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let dir = directory()?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 2 && args[0] == "--import-dotnet" {
        let [s, k, c] =
            akv_server::migrate::import(&Vault::open(&dir)?, std::path::Path::new(&args[1]))?;
        println!("Imported versions: {s} secrets, {k} keys, {c} certificates");
        return Ok(());
    }
    anyhow::ensure!(
        args.iter()
            .all(|a| a == "--web-ui" || a == "--headless" || a == "--container"),
        "Expected --import-dotnet <offline copy> or [--web-ui | --headless] [--container]"
    );
    let web = args.iter().any(|a| a == "--web-ui");
    anyhow::ensure!(
        !web || !args.iter().any(|a| a == "--headless"),
        "Select one mode"
    );
    let mut server = Server::listen(
        Vault::open(&dir)?,
        port()?,
        web,
        args.iter().any(|a| a == "--container"),
    )
    .await?;
    if web {
        println!("Web UI: https://localhost:{}/admin/", server.port);
    }
    println!(
        "https://localhost:{}  TLS: {}",
        server.port,
        dir.join("localhost.pem").display()
    );
    tokio::select! {
    result=&mut server.task=>result??,
    result=tokio::signal::ctrl_c()=>{result?;server.stop().await;}
    }
    Ok(())
}
