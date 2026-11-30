import { useLayoutEffect, useRef } from "react";
import AppLayout from "./layout/AppLayout";
import RecordingWorkspace from "./recording/RecordingWorkspace";
import SettingsDialog from "./settings/SettingsDialog";
import { useRecorderSettings } from "./settings/useRecorderSettings";

export default function App() {
  const recorder = useRecorderSettings();
  const dialog = useRef<HTMLDialogElement>(null);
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
      ready={recorder.ready}
      onUpdate={recorder.update}
    />
    <RecordingWorkspace
      settings={recorder.settings}
      version={recorder.version}
      ready={recorder.ready}
      desktop={recorder.desktop}
      output={output}
      error={recorder.error}
      warning={recorder.portable?.warning ?? null}
      onUpdate={recorder.update}
      onChooseFolder={recorder.chooseFolder}
      onOpenSettings={() => dialog.current?.showModal()}
    />
  </AppLayout>;
}
