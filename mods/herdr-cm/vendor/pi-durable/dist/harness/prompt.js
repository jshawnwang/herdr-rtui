import { getCurrentTools, getToolStateChanges, toToolDeclaration, } from "../../../pi-ai/dist/utils/transcript.js";
import { SystemEntry } from "../entries.js";
/** Sections in effect after replaying system messages in order: set in place, `null` deletes, re-adding appends. */
export function replaySections(messages) {
    const shown = new Map();
    for (const message of messages) {
        if (message.role !== "system" || message.sections === undefined)
            continue;
        for (const [key, value] of Object.entries(message.sections)) {
            if (value === null)
                shown.delete(key);
            else
                shown.set(key, value);
        }
    }
    return shown;
}
/**
 * Render the agent's sections in order. `undefined` omits a section; tagged text is wrapped as `<key>\n...\n</key>`. A
 * section that throws keeps its shown text, if any, and is reported; errors after `context` is aborted propagate.
 */
export async function renderSections(sections, input, shown, report, context) {
    const desired = new Map();
    for (const section of sections) {
        let text;
        try {
            text = await section.render(input, context);
        }
        catch (error) {
            if (context.abortSignal?.aborted)
                throw error;
            report(error, section);
            const kept = shown.get(section.key);
            if (kept !== undefined)
                desired.set(section.key, kept);
            continue;
        }
        if (text === undefined)
            continue;
        desired.set(section.key, section.tag === false ? text : `<${section.key}>\n${text}\n</${section.key}>`);
    }
    return desired;
}
/**
 * Plan the `pi.system` entry that makes the replayed sections and tools of `view` equal `desired` and `tools` in values;
 * `undefined` when nothing needs appending.
 *
 * - A head marker with no later `pi.system` entry in context: a complete baseline in the desired order that omits every
 *   retained earlier `pi.system` entry, written even when it restates the replayed values.
 * - Otherwise the minimal section patch (changed values, new sections, `null` removals) with the minimal tool changes
 *   (pi-ai's `getToolStateChanges`, as the coding agent declares them: new and changed declarations added, gone and
 *   changed ones removed). A section keeps the place the model has it in, also when its value changes; a new one or one
 *   that comes back appends. A tool keeps its place unless its declaration changed: new and changed ones append. So
 *   the shown order may differ from the desired one until the next baseline (restating everything to restore the order
 *   would re-send the whole prompt or tool set for no change in meaning).
 */
export function planSystemEntry(view, desired, tools, timestamp) {
    const head = view.head;
    if (head !== undefined && !view.entries.some((entry) => SystemEntry.is(entry) && entry.id > head.id)) {
        const edits = view.entries
            .filter((entry) => SystemEntry.is(entry))
            .map((entry) => ({ target: entry.id, action: "omit" }));
        const baseline = systemEntry(Object.fromEntries(desired), { toolsRemoved: [], toolsAdded: tools.map(toToolDeclaration) }, timestamp);
        return edits.length === 0 ? baseline : { ...baseline, edits };
    }
    const sections = planSections(replaySections(view.messages), desired);
    const changes = getToolStateChanges(getCurrentTools(view.messages), tools);
    const toolsChanged = changes.toolsRemoved.length > 0 || changes.toolsAdded.length > 0;
    return sections === undefined && !toolsChanged ? undefined : systemEntry(sections, changes, timestamp);
}
/**
 * The minimal section patch from `shown` to `desired`: each changed or new value, `null` for each section gone;
 * `undefined` when the values are equal. Order is not compared (see `planSystemEntry`).
 */
function planSections(shown, desired) {
    const patch = {};
    for (const [key, value] of shown) {
        const next = desired.get(key);
        if (next !== value)
            patch[key] = next ?? null;
    }
    for (const [key, value] of desired)
        if (!shown.has(key))
            patch[key] = value;
    return Object.keys(patch).length === 0 ? undefined : patch;
}
function systemEntry(sections, tools, timestamp) {
    const message = {
        role: "system",
        content: "",
        ...(sections === undefined ? {} : { sections }),
        ...(tools.toolsRemoved.length === 0 ? {} : { toolsRemoved: tools.toolsRemoved }),
        ...(tools.toolsAdded.length === 0 ? {} : { toolsAdded: tools.toolsAdded }),
        timestamp,
    };
    return { model: [message] };
}
//# sourceMappingURL=prompt.js.map