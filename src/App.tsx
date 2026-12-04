import { useLayoutEffect, useRef, useState } from "react";
import AppLayout from "./layout/AppLayout";
import RecordingWorkspace from "./recording/RecordingWorkspace";
import SettingsDialog from "./settings/SettingsDialog";
import { useRecorderSettings } from "./settings/useRecorderSettings";
import { useRecording } from "./recording/useRecording";
import FolderPickerDialog from "./settings/FolderPickerDialog";
import { useAppUpdate } from "./update/useAppUpdate";

export default function App() {
  const recorder = useRecorderSettings();
  const recording = useRecording(recorder.settings, recorder.ready);
  const update = useAppUpdate();
  const dialog = useRef<HTMLDialogElement>(null);
  const [folderOpen, setFolderOpen] = useState(false);
  const output = recorder.settings.outputDirectory
    ?? recorder.portable?.defaultOutputDirectory
    ?? "程序目录 / Recordings";

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = recorder.settings.theme;
  }, [recorder.settings.theme]);

  return <AppLayout status={recorder.status}>
    <SettingsDialog
      dialogRef={dialog}
      settings={recorder.settings}
      ready={recorder.ready && !recording.locked && !update.status.installing}
      onUpdate={recorder.update}
    />
    <RecordingWorkspace
      settings={recorder.settings}
      version={recorder.version}
      ready={recorder.ready && !update.status.installing}
      desktop={recorder.desktop}
      recording={recording}
      update={update}
      output={output}
      error={recorder.error}
      warning={recorder.portable?.warning ?? null}
      onUpdate={recorder.update}
      onChooseFolder={async () => { if (recorder.ready && recorder.desktop && !recording.locked) setFolderOpen(true); }}
      onOpenFolder={recorder.openFolder}
      openingFolder={recorder.openingFolder}
      onOpenSettings={() => dialog.current?.showModal()}
    />
    <FolderPickerDialog open={folderOpen} initialPath={output} onClose={() => setFolderOpen(false)} onSelect={path => recorder.update({ outputDirectory: path })} />
  </AppLayout>;
}
