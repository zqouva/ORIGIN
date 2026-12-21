import * as THREE from 'three';

import type { UrdfLink } from '@/types/index';
import { getVisualGeometryEntries } from '@/core/robot/visualBodies';

import { shouldSyncDirectLinkChildVisibility } from '@/shared/components/3d/robot/utils/runtimeVisibility';
import { syncCollisionGroupVisibility } from '@/shared/components/3d/robot/utils/collisionVisibilitySync';
import { syncCoplanarGroundDepth } from './coplanarGroundDepth';

type RuntimeVisibilityNode = THREE.Object3D & { isURDFLink?: boolean; isURDFCollider?: boolean; isURDFVisual?: boolean; isMesh?: boolean };
const runtimeNode = (node: THREE.Object3D): RuntimeVisibilityNode => node as RuntimeVisibilityNode;

function resolveLinkNameForNode(
  node: THREE.Object3D,
  inheritedLinkName: string | null,
): string | null {
  const explicitLinkName =
    typeof node.userData?.parentLinkName === 'string' && node.userData.parentLinkName
      ? node.userData.parentLinkName
      : null;

  return explicitLinkName ?? inheritedLinkName;
}

function shouldHideMjcfWorldRuntimeLink(
  sourceFormat: 'urdf' | 'mjcf',
  showMjcfWorldLink: boolean,
  runtimeLinkName: string | null,
): boolean {
  return sourceFormat === 'mjcf' && !showMjcfWorldLink && runtimeLinkName === 'world';
}

function isVisualGeometryVisible(
  linkData: UrdfLink | undefined,
  showVisual: boolean,
  forceHidden: boolean,
  objectIndex: number,
): boolean {
  if (forceHidden) {
    return false;
  }

  const geometry = linkData ? getVisualGeometryEntries(linkData).find((entry) => entry.objectIndex === objectIndex)?.geometry : undefined;
  return showVisual && linkData?.visible !== false && geometry?.visible !== false;
}

export interface SyncRobotGeometryVisibilityOptions {
  robot: THREE.Object3D;
  robotLinks?: Record<string, UrdfLink>;
  sourceFormat: 'urdf' | 'mjcf';
  showCollision: boolean;
  showVisual: boolean;
  showMjcfWorldLink?: boolean;
  showCollisionAlwaysOnTop?: boolean;
  highlightedMeshes?: ReadonlyMap<THREE.Mesh, unknown>;
}

export function syncRobotGeometryVisibility({
  robot,
  robotLinks,
  sourceFormat,
  showCollision,
  showVisual,
  showMjcfWorldLink = false,
  showCollisionAlwaysOnTop = true,
  highlightedMeshes,
}: SyncRobotGeometryVisibilityOptions): boolean {
  let changed = false;
  const isCollisionGroup = (node: THREE.Object3D): boolean =>
    Boolean(runtimeNode(node).isURDFCollider || node.userData?.isCollisionGroup === true);

  const walkNode = (node: THREE.Object3D, currentLinkName: string | null, inheritedVisualIndex: number) => {
    const nextLinkName = runtimeNode(node).isURDFLink && node.name ? node.name : currentLinkName;
    const linkName = resolveLinkNameForNode(node, nextLinkName);
    const linkData = linkName ? robotLinks?.[linkName] : undefined;
    const metadataIndex = node.userData?.visualObjectIndex;
    let visualIndex = Number.isInteger(metadataIndex) && metadataIndex >= 0 ? metadataIndex as number : inheritedVisualIndex;
    if (runtimeNode(node).isURDFLink) visualIndex = 0;
    else if (node.parent && runtimeNode(node.parent).isURDFLink && shouldSyncDirectLinkChildVisibility(node) && !(Number.isInteger(metadataIndex) && metadataIndex >= 0)) {
      visualIndex = node.parent.children.filter(shouldSyncDirectLinkChildVisibility).indexOf(node);
    }
    const forceHidden = shouldHideMjcfWorldRuntimeLink(sourceFormat, showMjcfWorldLink, linkName);

    if (isCollisionGroup(node)) {
      if (forceHidden) {
        if (node.visible !== false) {
          changed = true;
        }
        node.visible = false;
      } else {
        changed =
          syncCollisionGroupVisibility({
            collider: node,
            linkData,
            showCollision,
            showVisual,
            showCollisionAlwaysOnTop,
            // "Show Visual" is a presentation toggle and must not suppress
            // collision-only view. Respect per-link visibility only while
            // visuals are enabled.
            respectLinkVisibility: sourceFormat !== 'mjcf' && showVisual,
            highlightedMeshes,
          }) || changed;
      }

      if (!node.visible) {
        return;
      }
    }

    if (node.userData?.isVisualGroup) {
      const isVisible = isVisualGeometryVisible(linkData, showVisual, forceHidden, visualIndex);
      if (node.visible !== isVisible) {
        changed = true;
      }
      node.visible = isVisible;
    }

    if (shouldSyncDirectLinkChildVisibility(node)) {
      const isVisible = isVisualGeometryVisible(linkData, showVisual, forceHidden, visualIndex);
      if (node.visible !== isVisible) {
        changed = true;
      }
      node.visible = isVisible;
    }

    if (
      runtimeNode(node).isMesh &&
      node.userData?.isVisual &&
      !node.userData?.isCollision &&
      !node.userData?.isCollisionMesh
    ) {
      const isVisible = isVisualGeometryVisible(linkData, showVisual, forceHidden, visualIndex);
      if (node.visible !== isVisible) {
        changed = true;
      }
      node.visible = isVisible;
    }

    if (runtimeNode(node).isMesh && !node.userData?.isCollision && !node.userData?.isCollisionMesh) {
      let parent = node.parent;
      let isUrdfVisual = false;

      while (parent && parent !== robot) {
        if (runtimeNode(parent).isURDFVisual) {
          isUrdfVisual = true;
          break;
        }
        if (isCollisionGroup(parent)) {
          break;
        }
        parent = parent.parent;
      }

      if (isUrdfVisual) {
        const isVisible = isVisualGeometryVisible(linkData, showVisual, forceHidden, visualIndex);
        if (node.visible !== isVisible) {
          changed = true;
        }
        node.visible = isVisible;
      }
    }

    for (let index = 0; index < node.children.length; index += 1) {
      walkNode(node.children[index], nextLinkName, visualIndex);
    }
  };

  for (let index = 0; index < robot.children.length; index += 1) {
    walkNode(robot.children[index], null, 0);
  }

  // The loader sets the depth policy from the projected model, including mixed assemblies.
  return syncCoplanarGroundDepth(robot) || changed;
}
