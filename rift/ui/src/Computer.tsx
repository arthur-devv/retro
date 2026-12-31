import { useEffect, useState } from "react";
import type { Hardware } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { bytes } from "./format";
import * as ipc from "./ipc";
import { Facts, Section } from "./Split";

/** What this computer is made of, as far as games care. */
export function ComputerSheet({ onClose }: { onClose: () => void }) {
  const [found, setFound] = useState<Hardware | null>(null);
  const [overlay, setOverlay] = useState(false);
  useEffect(() => {
    ipc.hardware().then(setFound);
    ipc.preferences().then((p) => setOverlay(p["overlay"] === true));
  }, []);
  const mangohud = found?.helpers.some((h) => h.name === "MangoHud" && h.present);
  return (
    <Sheet
      title="This Computer"
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={onClose}>
            Done
          </PillButton>
          {mangohud && (
            <PillButton
              on={overlay}
              onClick={() => {
                setOverlay(!overlay);
                ipc.setPreference("overlay", !overlay);
              }}
            >
              Show frame rate over games: {overlay ? "on" : "off"}
            </PillButton>
          )}
        </>
      }
    >
      {found && (
        <div className="flex flex-col gap-16">
          <Facts
            facts={[
              ["Processor", [found.processor, `${found.threads} threads`, found.vectors].filter(Boolean).join("  ·  ")],
              ["Memory", bytes(found.memory)],
              ...found.graphics.map((g): [string, string] => [
                "Graphics",
                [g.name, g.driver, g.vulkan && `Vulkan ${g.vulkan}`].filter(Boolean).join("  ·  "),
              ]),
              ["System", `${found.system}  ·  ${found.kernel}`],
            ]}
          />
          <Section title="Used when installed">
            <Facts facts={found.helpers.map((h) => [h.name, h.present ? `Found  ·  ${h.about}` : `Not found  ·  ${h.about}`])} />
          </Section>
        </div>
      )}
    </Sheet>
  );
}
