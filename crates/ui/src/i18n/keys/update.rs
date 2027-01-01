//! Schlüssel: Updater (ADR 0102).

use super::*;

keys! {
    /// Feste Texte: Updater.
    UpdateKey => update, &'static str;
        TitleSignature,
        TitleManual,
        TitleFailed,
        DetailSignature,
        DetailOffline,
        DetailRateLimited,
        DetailCancelled,
        DetailDiskFull,
        DetailReadOnly,
        Disabled,
        BlockRecording,
        BlockPlaying,
        BlockPendingTake,
        BlockExport,
        BlockJob,
        BlockSaving,
        AlreadyLoading,
        AlreadyChecking,
        Checking,
        UpToDateTitle,
        Loaded,
        DownloadCancelled,
        QuestionTitle,
        QuestionDetail,
        QuestionYes,
        QuestionNo,
        Cancelling,
        Restart,
        Available,
        Downloaded,
        Later,
        Skip,
        Download,
        Notes,
        RestartNote,
        Installing,
        RestartAnyway,
}

/// Texte mit Werten rund um Updates.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub enum UpdateMsg<'a> {
    MissingTool {
        name: &'a str,
    },
    ManualInstall {
        version: &'a str,
    },
    UpToDate {
        version: &'a str,
    },
    Mark {
        version: &'a str,
    },
    Progress {
        percent: u8,
    },
    VersionReady {
        version: &'a str,
    },
    Headline {
        version: &'a str,
        size: &'a str,
        current: &'a str,
    },
    NewFormat {
        version: &'a str,
    },
}

impl UpdateMsg<'_> {
    /// Der Text in `lang`.
    pub fn text_in(self, lang: Lang) -> String {
        match lang {
            Lang::En => en::update::msg(self),
            Lang::De => de::update::msg(self),
        }
    }

    /// Der Text in der gewählten Sprache.
    pub fn text(self) -> String {
        self.text_in(current())
    }
}
