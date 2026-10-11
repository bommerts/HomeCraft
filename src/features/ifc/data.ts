// Plan data the IFC feature adds (all optional; see docs/ARCHITECTURE.md).

import '../../core/shared';

declare module '../../core/model' {
  interface PlanData {
    /**
     * Seed for the IFC GlobalIds of this plan (a UUID). Exported GlobalIds
     * are derived from it and each entity's id, so re-exports keep them.
     */
    ifcProjectId?: string;
  }
  interface Level {
    /** GlobalId of the IfcBuildingStorey this level was imported from. */
    ifcGuid?: string;
  }
  interface Wall {
    /** GlobalId of the IFC wall this wall was imported from. */
    ifcGuid?: string;
  }
  interface Opening {
    /** GlobalId of the IFC door/window this opening was imported from. */
    ifcGuid?: string;
  }
  interface RoomTag {
    /** GlobalId of the IfcSpace this room tag was imported from. */
    ifcGuid?: string;
  }
  interface PlacedObject {
    /** GlobalId of the IFC element this object was imported from. */
    ifcGuid?: string;
  }
}

export {};
