/**
 * Commits any text being edited, since fields only commit when they lose focus.
 *
 * Use this whenever an action can change the selection while a property is being edited,
 * e.g., clicking on the canvas to deselect something or changing tabs. Or when we want the latest version
 * of something (when saving a file).
 */
export function commitFocused() {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

/** Whether an element is for typing text, which has its own shortcuts and context menu. */
export function isTextField(
    target: EventTarget | null,
): target is HTMLInputElement | HTMLTextAreaElement {
    return (
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement &&
            !["range", "checkbox", "radio"].includes(target.type))
    );
}
