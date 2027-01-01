//! English: Updater.

use crate::i18n::{UpdateKey, UpdateMsg};

pub(crate) fn text(key: UpdateKey) -> &'static str {
    use UpdateKey as K;
    match key {
        K::TitleSignature => "Update discarded: invalid signature",
        K::TitleManual => "Please install once by hand",
        K::TitleFailed => "Update not possible",
        K::DetailSignature => {
            "The file is not verifiably from the Arpeo project or it was changed. It will not be installed, your current version stays as it is."
        }
        K::DetailOffline => {
            "No connection to GitHub. Check your internet connection and try again."
        }
        K::DetailRateLimited => {
            "GitHub is not accepting requests from here right now. Try again later."
        }
        K::DetailCancelled => "Cancelled.",
        K::DetailDiskFull => "Not enough free disk space for the update.",
        K::DetailReadOnly => {
            "Arpeo is not allowed to write to its program folder. Download the new version from https://github.com/jona1502/arpeo_daw/releases and install it yourself."
        }
        K::Disabled => "Updates are off.",
        K::BlockRecording => "Stop the recording first",
        K::BlockPlaying => "Stop playback first",
        K::BlockPendingTake => "The recording is still being read in",
        K::BlockExport => "Finish or cancel the export first",
        K::BlockJob => "An import, stretch or freeze is still running",
        K::BlockSaving => "Still saving",
        K::AlreadyLoading => "The update is already downloading",
        K::AlreadyChecking => "Already checking",
        K::Checking => "Checking for updates …",
        K::UpToDateTitle => "Arpeo is up to date",
        K::Loaded => "Update downloaded, press “Restart” above",
        K::DownloadCancelled => "Download cancelled",
        K::QuestionTitle => "Check for updates at startup?",
        K::QuestionDetail => {
            "When checking, Arpeo asks GitHub for new versions. GitHub sees your IP address and the time; Arpeo sends no identifier and no usage data."
        }
        K::QuestionYes => "Yes, check",
        K::QuestionNo => "No",
        K::Cancelling => "Cancelling …",
        K::Restart => "Restart",
        K::Available => "Update available",
        K::Downloaded => "Update downloaded",
        K::Later => "Later",
        K::Skip => "Skip this version",
        K::Download => "Download and install",
        K::Notes => "What's new",
        K::RestartNote => "To install, Arpeo restarts and opens the same project again.",
        K::Installing => "Installing update …",
        K::RestartAnyway => "Restart anyway",
    }
}

pub(crate) fn msg(msg: UpdateMsg<'_>) -> String {
    use UpdateMsg as M;
    match msg {
        M::MissingTool { name } => {
            format!("The program “{name}” is missing. Install it and try again.")
        }
        M::ManualInstall { version } => format!(
            "Version {version} cannot be installed from within Arpeo. Download it from \
             https://github.com/jona1502/arpeo_daw/releases, unpack it and run install.sh. \
             Projects and settings are kept."
        ),
        M::UpToDate { version } => format!("Version {version} is the newest."),
        M::Mark { version } => format!("Update {version}"),
        M::Progress { percent } => format!("Update {percent} %"),
        M::VersionReady { version } => format!("Version {version} is downloaded"),
        M::Headline {
            version,
            size,
            current,
        } => format!("Arpeo {version} · {size} (now {current})"),
        M::NewFormat { version } => format!(
            "New project format: your current version can no longer open projects saved by \
             version {version}."
        ),
    }
}
