use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

pub const BUS_NAME: &str = "org.commons.Collaboration";
pub const OBJECT_PATH: &str = "/org/commons/Collaboration";

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct CurrentUser {
    pub principal_id: String,
    pub account: String,
    pub uid: u32,
}

#[zbus::proxy(
    interface = "org.commons.Collaboration1",
    default_service = "org.commons.Collaboration",
    default_path = "/org/commons/Collaboration"
)]
pub trait Collaboration {
    fn get_current_user(&self) -> zbus::Result<CurrentUser>;
    fn ready(&self) -> zbus::Result<u32>;
    fn bind_user(&self, account: &str) -> zbus::Result<CurrentUser>;
    fn disable_user(&self, principal_id: &str) -> zbus::Result<()>;
    fn rebind_user(
        &self,
        principal_id: &str,
        account: &str,
        expected_old_uid: u32,
    ) -> zbus::Result<CurrentUser>;
}
