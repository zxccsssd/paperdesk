use crate::TaskRecord;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskPaths {
    tasks_root: PathBuf,
    task_id: String,
}

impl TaskPaths {
    pub fn new(tasks_root: impl Into<PathBuf>, task_id: impl Into<String>) -> Self {
        Self {
            tasks_root: tasks_root.into(),
            task_id: task_id.into(),
        }
    }

    pub fn from_task_record(tasks_root: impl Into<PathBuf>, task: &TaskRecord) -> Self {
        Self::new(tasks_root, task.task_id.clone())
    }

    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    pub fn tasks_root(&self) -> &Path {
        &self.tasks_root
    }

    pub fn task_dir(&self) -> PathBuf {
        self.tasks_root.join(&self.task_id)
    }

    pub fn task_json(&self) -> PathBuf {
        self.task_dir().join("task.json")
    }

    pub fn task_json_tmp(&self) -> PathBuf {
        with_suffix(self.task_json(), ".tmp")
    }

    pub fn input_dir(&self) -> PathBuf {
        self.task_dir().join("input")
    }

    pub fn original_input_txt(&self) -> PathBuf {
        self.input_dir().join("original_input.txt")
    }

    pub fn import_csv(&self) -> PathBuf {
        self.input_dir().join("import.csv")
    }

    pub fn items_dir(&self) -> PathBuf {
        self.task_dir().join("items")
    }

    pub fn item(&self, seq_no: u32) -> TaskItemPaths {
        TaskItemPaths::new(self.items_dir(), seq_no)
    }

    pub fn failures_csv(&self) -> PathBuf {
        self.task_dir().join("failures.csv")
    }

    pub fn failures_csv_tmp(&self) -> PathBuf {
        with_suffix(self.failures_csv(), ".tmp")
    }

    pub fn events_log(&self) -> PathBuf {
        self.task_dir().join("events.log")
    }

    pub fn events_log_tmp(&self) -> PathBuf {
        with_suffix(self.events_log(), ".tmp")
    }

    pub fn summary_json(&self) -> PathBuf {
        self.task_dir().join("summary.json")
    }

    pub fn summary_json_tmp(&self) -> PathBuf {
        with_suffix(self.summary_json(), ".tmp")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItemPaths {
    items_dir: PathBuf,
    seq_no: u32,
}

impl TaskItemPaths {
    pub fn new(items_dir: impl Into<PathBuf>, seq_no: u32) -> Self {
        Self {
            items_dir: items_dir.into(),
            seq_no,
        }
    }

    pub fn seq_no(&self) -> u32 {
        self.seq_no
    }

    pub fn dir(&self) -> PathBuf {
        self.items_dir.join(format_item_seq(self.seq_no))
    }

    pub fn pdf(&self) -> PathBuf {
        self.dir().join("paper.pdf")
    }

    pub fn pdf_part(&self) -> PathBuf {
        with_suffix(self.pdf(), ".part")
    }

    pub fn metadata_json(&self) -> PathBuf {
        self.dir().join("metadata.json")
    }

    pub fn metadata_json_tmp(&self) -> PathBuf {
        with_suffix(self.metadata_json(), ".tmp")
    }

    pub fn citation_bib(&self) -> PathBuf {
        self.dir().join("citation.bib")
    }

    pub fn citation_ris(&self) -> PathBuf {
        self.dir().join("citation.ris")
    }

    pub fn source_json(&self) -> PathBuf {
        self.dir().join("source.json")
    }

    pub fn source_json_tmp(&self) -> PathBuf {
        with_suffix(self.source_json(), ".tmp")
    }
}

pub fn format_item_seq(seq_no: u32) -> String {
    format!("{seq_no:03}")
}

pub fn format_item_id(task_id: &str, seq_no: u32) -> String {
    format!("{task_id}_item_{}", format_item_seq(seq_no))
}

fn with_suffix(path: PathBuf, suffix: &str) -> PathBuf {
    let mut os = OsString::from(path.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}
