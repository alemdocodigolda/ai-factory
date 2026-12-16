use super::*;
use crate::bootstrap::team::evidence::{bounded, valid_digest};
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 1_048_576;
const INVALID: &str = "Histórico de orientação inválido";

pub(super) struct History {
    file: Option<File>,
    scope: String,
    len: usize,
    head: String,
    pub active: Option<(String, String)>,
    target: &'static str,
    uses: BTreeMap<String, (String, Usage)>,
}

impl History {
    pub fn open(root: &Path, target: &'static str, create: bool) -> io::Result<Self> {
        Self::acquire(root, target, create, File::lock)
    }

    fn acquire(
        root: &Path,
        target: &'static str,
        create: bool,
        lock: fn(&File) -> io::Result<()>,
    ) -> io::Result<Self> {
        let local = root.join(".factory");
        require(local.symlink_metadata()?.is_dir(), INVALID)?;
        let project = project::sha256(root.canonicalize()?.as_os_str().as_encoded_bytes())?;
        let path = local.join(format!("guidance-{target}.tsv"));
        let history = Self {
            file: None,
            len: 0,
            scope: format!("v1\t{project}\t{target}"),
            head: "-".into(),
            active: None,
            target,
            uses: BTreeMap::new(),
        };
        let file = match feedback::journal(&path, create) {
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(history),
            result => result?,
        };
        history.load(file, lock)
    }

    fn load(mut self, file: File, lock: fn(&File) -> io::Result<()>) -> io::Result<Self> {
        require(file.metadata()?.mode() & 0o077 == 0, INVALID)?;
        lock(&file)?;
        let log = bounded(&file, LIMIT)?;
        for line in log.split_inclusive('\n') {
            self.apply(line)?;
        }
        self.len = log.len();
        self.file = Some(file);
        Ok(self)
    }

    fn prefix(&self) -> String {
        format!("{}\t{}\t", self.scope, self.head)
    }

    fn apply(&mut self, line: &str) -> io::Result<()> {
        let (body, id) = line
            .strip_suffix('\n')
            .and_then(|line| line.rsplit_once('\t'))
            .ok_or(Error::other(INVALID))?;
        require(project::sha256(body.as_bytes())? == id, INVALID)?;
        let data = body
            .strip_prefix(&self.prefix())
            .ok_or(Error::other(INVALID))?;
        let mut fields = data.splitn(3, '\t');
        fields
            .next()
            .and_then(|stamp| stamp.parse::<u128>().ok())
            .ok_or(Error::other(INVALID))?;
        let action = fields.next().ok_or(Error::other(INVALID))?;
        let payload = fields.next().ok_or(Error::other(INVALID))?;
        self.change(action, payload, id)?;
        self.head = id.into();
        Ok(())
    }

    fn change(&mut self, action: &str, payload: &str, id: &str) -> io::Result<()> {
        match action {
            "approve" | "decline" => {
                approval::hashes(payload)?;
                self.active = (action == "approve").then(|| (id.to_owned(), payload.to_owned()));
            }
            "withdraw" => {
                require(valid_digest(payload) && self.current() == payload, INVALID)?;
                self.active = None;
            }
            "use" => self.register(payload)?,
            _ => return Err(Error::other(INVALID)),
        }
        Ok(())
    }

    pub fn current(&self) -> &str {
        self.active.as_ref().map_or("-", |(id, _)| id)
    }

    pub fn review(&self, evidence: &str) -> io::Result<String> {
        project::sha256(format!("{}review\t{evidence}", self.prefix()).as_bytes())
    }

    pub fn append(&mut self, action: &str, payload: &str) -> io::Result<()> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(Error::other)?
            .as_nanos();
        let body = format!("{}{stamp}\t{action}\t{payload}", self.prefix());
        let hash = project::sha256(body.as_bytes())?;
        let line = format!("{body}\t{hash}\n");
        require((self.len + line.len()) as u64 <= LIMIT, "Histórico cheio")?;
        self.apply(&line)?;
        let file = self.file.as_mut().ok_or(Error::other(INVALID))?;
        file.write_all(line.as_bytes())?;
        file.sync_data()?;
        self.len += line.len();
        Ok(())
    }
}

// A later withdrawal must not erase a verified earlier call.
#[derive(PartialEq, Eq, Debug)]
pub(in crate::bootstrap::team) struct Usage {
    pub approval_sha256: String,
    pub revision_sha256: String,
    pub current_sha256: String,
    pub guidance_sha256: String,
    pub target: &'static str,
}

impl History {
    pub fn approved(&self) -> io::Result<Usage> {
        let (key, proof) = self.active.as_ref().ok_or(Error::other(INVALID))?;
        let [revision, current, guidance, ..] = approval::hashes(proof)?;
        Ok(Usage {
            approval_sha256: key.clone(),
            revision_sha256: revision.into(),
            current_sha256: current.into(),
            guidance_sha256: guidance.into(),
            target: self.target,
        })
    }

    fn register(&mut self, payload: &str) -> io::Result<()> {
        let parts = payload.split('\t').collect::<Vec<_>>();
        let [key, selection, record] = parts.as_slice() else {
            return Err(Error::other(INVALID));
        };
        let approved = self.approved()?;
        require(
            *key == approved.approval_sha256 && valid_digest(selection) && valid_digest(record),
            INVALID,
        )?;
        require(
            self.uses
                .insert((*selection).into(), ((*record).into(), approved))
                .is_none(),
            INVALID,
        )
    }
}

pub(in crate::bootstrap::team) fn usage(
    root: &Path,
    selection: &str,
    record: &str,
) -> io::Result<Option<Usage>> {
    let mut result = None;
    for case in CASES.iter().filter(|c| c.role == "qa") {
        // An active dispatch holds the exclusive lock until its receipt is saved.
        let mut h = History::acquire(root, case.id, false, |f| Ok(f.try_lock_shared()?))?;
        if let Some((hash, used)) = h.uses.remove(selection) {
            require(
                result.is_none() && hash == project::sha256(record.as_bytes())?,
                INVALID,
            )?;
            used.verify(record, selection)?;
            result = Some(used);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_rejects_illegal_transitions_including_a_well_formed_but_stale_withdrawal() {
        let temp = Temp::new().unwrap();
        let root = &temp.path;
        let r = approval::fixture(root, "New.");
        let empty = History::open(root, r.plan.target, false).unwrap();
        assert_eq!(empty.len, 0);
        let key = r.decide_now("approve");
        let mut h = History::open(root, r.plan.target, false).unwrap();
        assert!(h.append("grant", &r.evidence).is_err());
        assert!(h.append("withdraw", &"f".repeat(64)).is_err());
        assert_eq!(h.current(), key);
        h.append("withdraw", &key).unwrap();
        assert!(h.append("withdraw", &key).is_err());
        assert!(h.append("withdraw", "-").is_err());
        h.len = LIMIT as usize;
        assert!(h.append("approve", &r.evidence).is_err());
    }
}
