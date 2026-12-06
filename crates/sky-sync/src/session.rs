//! Signing Sky in and out. Requests to the server are made without the lock
//! of the folder. The device token goes only to the address it was issued
//! for; a scanned code that names another server is not used before the app
//! asked (the rule of Trail: [`SkySyncError::OtherServer`]).

use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::link::{CodeLink, parse_code_link};
use core_sync::text::{normalize_address, normalize_password};
use core_sync::wire::{AppKind, Login, NewDevice, RedeemDeviceCode, RedeemInvite};

use crate::account::Account;
use crate::{AccountInfo, SignIn, SkySync, SkySyncError};

/// How to sign in, at which address. Holds secrets: no `Debug`.
enum Request {
    Password { login: String, password: String },
    Invite { code: String, password: String },
    DeviceCode { code: String },
}

/// The address to use: the one entered, unless a scanned code names
/// another one (then the app asks first) or none is entered.
fn address_for(entered: &str, named: Option<String>) -> Result<String, SkySyncError> {
    let entered = normalize_address(entered);
    match named {
        None => entered.ok_or(SkySyncError::Sync(SyncError::BadAddress)),
        Some(named) => match normalize_address(&named) {
            Some(address) if entered.as_ref() == Some(&address) => Ok(address),
            Some(_) => Err(SkySyncError::OtherServer { server: named }),
            None => Err(SkySyncError::Sync(SyncError::InvalidCode)),
        },
    }
}

/// The address and the request of `how`; a code may be a scanned code link.
fn resolve(server: &str, how: SignIn) -> Result<(String, Request), SkySyncError> {
    let invalid = SkySyncError::Sync(SyncError::InvalidCode);
    match how {
        SignIn::Password { login, password } => {
            let address = address_for(server, None)?;
            Ok((address, Request::Password { login, password }))
        }
        SignIn::Invite { code, password } => {
            let (named, code) = match parse_code_link(&code) {
                Some(CodeLink::Invite { server, code }) => (server, code),
                Some(CodeLink::Login { .. }) => return Err(invalid),
                None => (None, code.trim().to_owned()),
            };
            let address = address_for(server, named)?;
            Ok((address, Request::Invite { code, password }))
        }
        SignIn::DeviceCode { code } => {
            let (named, code) = match parse_code_link(&code) {
                Some(CodeLink::Login { server, code }) => (Some(server), code),
                Some(CodeLink::Invite { .. }) => return Err(invalid),
                None => (None, code.trim().to_owned()),
            };
            let address = address_for(server, named)?;
            Ok((address, Request::DeviceCode { code }))
        }
    }
}

impl SkySync {
    pub fn sign_in(
        &self,
        server: &str,
        device_name: &str,
        how: SignIn,
    ) -> Result<AccountInfo, SkySyncError> {
        let (address, request) = resolve(server, how)?;
        let client = AccountClient::new(&address)?;
        let device = NewDevice {
            name: device_name.to_owned(),
            app: AppKind::Sky,
        };
        let session = match request {
            Request::Password { login, password } => {
                // No such password can be right.
                let password = normalize_password(&password).ok_or(SyncError::WrongCredentials)?;
                ready(&client)?;
                client.login(&Login {
                    login,
                    password,
                    device,
                })
            }
            Request::Invite { code, password } => {
                let password = normalize_password(&password).ok_or(SyncError::WeakPassword)?;
                ready(&client)?;
                client.redeem_invite(&RedeemInvite {
                    code,
                    password,
                    device,
                })
            }
            Request::DeviceCode { code } => {
                ready(&client)?;
                client.redeem_device_code(&RedeemDeviceCode { code, device })
            }
        }?;
        let account = Account {
            user: session.user.id,
            login: session.user.login.clone(),
            display: session.user.display.clone(),
            server: client.address().to_owned(),
            device: session.device.id,
            token: Some(session.token.clone()),
            cursor: 0,
            last_sync_at_ms: None,
        };
        let earlier = {
            let mut locked = self.folder.lock();
            let earlier = locked.account();
            if let Err(e) = locked.begin(&account) {
                drop(locked);
                // The device that just came to be goes again, as far as possible.
                let _ = client.remove_device(&session.token, session.device.id);
                return Err(e.into());
            }
            earlier
        };
        self.reset_pace();
        // Signed in anew while an earlier access still works: that device goes.
        if let Some(earlier) = earlier
            && let Some(token) = &earlier.token
            && earlier.server == account.server
            && earlier.device != account.device
        {
            let _ = client.remove_device(token, earlier.device);
        }
        Ok(account.info())
    }

    /// Forgets account and state; the flights stay. Tells the server, if it can be reached.
    pub fn sign_out(&self) {
        let account = self.folder.lock().account();
        if let Some(account) = account
            && let Some(token) = &account.token
            && let Ok(client) = AccountClient::new(&account.server)
        {
            let _ = client.remove_device(token, account.device);
        }
        let _ = self.folder.lock().forget();
        self.reset_pace();
    }

    /// The address of the server changed: like `sign_out`, without a word to the old address.
    pub fn server_changed(&self, server: &str) {
        let mut locked = self.folder.lock();
        let Some(account) = locked.account() else {
            return;
        };
        if normalize_address(server).as_ref() == Some(&account.server) {
            return;
        }
        let _ = locked.forget();
        drop(locked);
        self.reset_pace();
    }
}

/// The server has accounts.
fn ready(client: &AccountClient) -> Result<(), SyncError> {
    if client.status()?.accounts {
        Ok(())
    } else {
        Err(SyncError::AccountsOff)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use super::*;
    use core_sync::link::{invite_link, login_link};

    const SERVER: &str = "http://192.0.2.1:8770";

    #[test]
    fn a_code_link_for_the_entered_server_is_used() {
        let link = invite_link(Some(SERVER), "ABCDEFGH2345");
        let how = SignIn::Invite {
            code: link,
            password: "x".into(),
        };
        let (address, request) = resolve("192.0.2.1:8770/", how).unwrap();
        assert_eq!(address, "http://192.0.2.1:8770/");
        let Request::Invite { code, .. } = request else {
            panic!("not an invitation");
        };
        assert_eq!(code, "ABCDEFGH2345");

        // Without a server in it, the one entered.
        let how = SignIn::Invite {
            code: invite_link(None, "ABCDEFGH2345"),
            password: "x".into(),
        };
        assert_eq!(resolve(SERVER, how).unwrap().0, "http://192.0.2.1:8770/");
    }

    #[test]
    fn a_code_link_for_another_server_is_asked_about() {
        let how = SignIn::DeviceCode {
            code: login_link("http://198.51.100.7:8770/", "ABCDEFGH2345"),
        };
        let error = resolve(SERVER, how).err().unwrap();
        assert_eq!(
            error,
            SkySyncError::OtherServer {
                server: "http://198.51.100.7:8770/".into()
            }
        );
        // Nothing entered yet: asked as well.
        let how = SignIn::DeviceCode {
            code: login_link(SERVER, "ABCDEFGH2345"),
        };
        assert!(matches!(
            resolve("", how),
            Err(SkySyncError::OtherServer { .. })
        ));
    }

    #[test]
    fn a_link_of_the_other_kind_is_no_code() {
        let how = SignIn::DeviceCode {
            code: invite_link(Some(SERVER), "ABCDEFGH2345"),
        };
        assert_eq!(
            resolve(SERVER, how).err(),
            Some(SkySyncError::Sync(SyncError::InvalidCode))
        );
        let how = SignIn::Invite {
            code: login_link(SERVER, "ABCDEFGH2345"),
            password: "x".into(),
        };
        assert_eq!(
            resolve(SERVER, how).err(),
            Some(SkySyncError::Sync(SyncError::InvalidCode))
        );
    }

    #[test]
    fn a_plain_code_needs_an_address() {
        let how = SignIn::DeviceCode {
            code: " ABCD-EFGH-2345 ".into(),
        };
        assert_eq!(
            resolve("", how).err(),
            Some(SkySyncError::Sync(SyncError::BadAddress))
        );
    }
}
