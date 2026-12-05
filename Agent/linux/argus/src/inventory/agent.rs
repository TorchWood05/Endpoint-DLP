#![allow(dead_code)]

use uuid::Uuid;

#[derive(Debug)]
pub struct AgentInfo {
    pub id: Option<Uuid>,
    pub name: Option<String>,
    pub version: String,
    pub agent_type: Option<String>,
    pub enrollment_status: EnrollmentStatus,
    pub groups: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnrollmentStatus {
    NotEnrolled,
    Pending,
    Enrolled,
    Revoked,
}

impl AgentInfo {
    pub fn new() -> Self {
        Self {
            id: None,
            name: None,
            version: env!("CARGO_PKG_VERSION").to_string(),
            agent_type: None,
            enrollment_status: EnrollmentStatus::NotEnrolled,
            groups: Vec::new(),
        }
    }

    pub fn generate_agent_id(&mut self) {
        if self.id.is_none() {
            self.id = Some(Uuid::new_v4());
        }

        self.enrollment_status = EnrollmentStatus::NotEnrolled;
    }

    pub fn id(&self) -> Option<&Uuid> {
        self.id.as_ref()
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn set_name(&mut self, name: String) {
        self.name = Some(name);
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn enrollment_status(&self) -> &EnrollmentStatus {
        &self.enrollment_status
    }

    pub fn is_enrolled(&self) -> bool {
        self.enrollment_status == EnrollmentStatus::Enrolled
    }

    pub fn mark_pending(&mut self) {
        self.enrollment_status = EnrollmentStatus::Pending;
    }

    pub fn mark_enrolled(&mut self) {
        self.enrollment_status = EnrollmentStatus::Enrolled;
    }

    pub fn mark_revoked(&mut self) {
        self.enrollment_status = EnrollmentStatus::Revoked;
    }

    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    pub fn set_groups(&mut self, groups: Vec<String>) {
        self.groups = groups;
    }

    pub fn add_group(&mut self, group: String) {
        if !self.groups.contains(&group) {
            self.groups.push(group);
        }
    }

    pub fn remove_group(&mut self, group: &str) {
        self.groups.retain(|g| g != group);
    }
}
