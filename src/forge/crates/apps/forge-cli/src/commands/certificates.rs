//! `forge certificates`.

use clap::Subcommand;
use reqwest::Method;

use crate::error::Result;
use crate::out::{self};
use crate::support::confirm;
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum CertificatesCmd {
    /// Uploaded and issued certificates.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Upload a certificate from a JSON spec (`--file cert.json`; holds the PEMs).
    Create {
        #[arg(long)]
        file: String,
    },
    /// Delete a certificate.
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn certificates(g: &Global, cmd: CertificatesCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        CertificatesCmd::List { paging } => {
            let v = api.get("/api/v1/certificates").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("DOMAINS", "/domains"),
                    ("EXPIRES", "/not_after"),
                    ("ISSUER", "/issuer"),
                ]),
                paging,
            );
            Ok(())
        }
        CertificatesCmd::Create { file } => {
            let body = file_body(&mut api, "POST", "/api/v1/certificates", &file).await?;
            show(g, &api.post("/api/v1/certificates", &body).await?, None)
        }
        CertificatesCmd::Delete { id, yes } => {
            confirm(g, yes, &format!("Delete certificate {id}?"))?;
            show(g, &api.call(Method::DELETE, &format!("/api/v1/certificates/{}", enc(&id)), None).await?, None)
        }
    }
}
