import { useCallback, useEffect, useState } from 'react';

import { registerUnsavedChangesBaselineMarker } from '@/app/utils/unsavedChangesBaseline';
import {
  isRegressionBeforeUnloadPromptSuppressed,
  subscribeRegressionBeforeUnloadPromptSuppression,
} from '@/shared/debug/regressionPromptSuppression';
import { createStableJsonSnapshot } from '@/shared/utils/robot/semanticSnapshot';
import { useWorkspaceStore } from '@/store/workspaceStore';
import type { AssemblyState } from '@/types';
import { useAssetsStore } from '@/store/assetsStore';
import { EMBEDDED_CODE_PATH } from '@/origin/lab/embeddedCode';
import { ANIMATION_PATH } from '@/origin/animation/animation';

function createWorkspaceSnapshotReader() {
  // Retain only the latest immutable workspace, not serialized copies of every
  // workspace still reachable through undo history.
  let cached: { workspace: AssemblyState; snapshot: string } | undefined;
  return (workspace: AssemblyState): string => {
    if (cached?.workspace !== workspace) {
      cached = { workspace, snapshot: createStableJsonSnapshot(workspace) };
    }
    return cached.snapshot;
  };
}

export function useUnsavedChangesPrompt() {
  const [getWorkspaceSnapshot] = useState(createWorkspaceSnapshotReader);
  const currentSnapshot = useWorkspaceStore((state) =>
    getWorkspaceSnapshot(state.workspace),
  );
  const currentCode = useAssetsStore((state) => state.allFileContents[EMBEDDED_CODE_PATH]);
  const currentAnimation = useAssetsStore((state) => state.allFileContents[ANIMATION_PATH]);
  const [baseline, setBaseline] = useState(() => ({ workspace: currentSnapshot, code: currentCode, animation: currentAnimation }));
  const [beforeUnloadPromptSuppressed, setBeforeUnloadPromptSuppressed] = useState(() =>
    isRegressionBeforeUnloadPromptSuppressed(),
  );

  const markCurrentStateSaved = useCallback(() => {
    setBaseline({ workspace: getWorkspaceSnapshot(useWorkspaceStore.getState().workspace), code: useAssetsStore.getState().allFileContents[EMBEDDED_CODE_PATH], animation: useAssetsStore.getState().allFileContents[ANIMATION_PATH] });
  }, [getWorkspaceSnapshot]);
  const hasUnsavedChanges = currentSnapshot !== baseline.workspace || currentCode !== baseline.code || currentAnimation !== baseline.animation;

  useEffect(() => {
    registerUnsavedChangesBaselineMarker(markCurrentStateSaved);
    return () => registerUnsavedChangesBaselineMarker(null);
  }, [markCurrentStateSaved]);

  useEffect(() =>
    subscribeRegressionBeforeUnloadPromptSuppression(
      setBeforeUnloadPromptSuppressed,
    ), []);

  useEffect(() => {
    if (typeof window === 'undefined' || !hasUnsavedChanges || beforeUnloadPromptSuppressed) {
      return undefined;
    }

    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = '';
      return '';
    };
    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, [beforeUnloadPromptSuppressed, hasUnsavedChanges]);

  return { hasUnsavedChanges, markCurrentStateSaved };
}
