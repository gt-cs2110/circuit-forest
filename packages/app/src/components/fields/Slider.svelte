<script lang="ts">
    let {
        label,
        value,
        min,
        max,
        mark,
        onchange,
    }: {
        label: string;
        /** this can be between steps, but the slider itself only picks whole numbers */
        value: number;
        min: number;
        max: number;
        mark: number;
        onchange: (value: number) => void;
    } = $props();

    function handleInput(e: Event & { currentTarget: HTMLInputElement }) {
        const next = Math.round(e.currentTarget.valueAsNumber);
        e.currentTarget.value = next.toString();
        onchange(next);
    }

    // Browser's arrow key steps are too small to reach the next whole number
    const steps: Record<string, number> = {
        ArrowUp: 1,
        ArrowRight: 1,
        ArrowDown: -1,
        ArrowLeft: -1,
    };
    function handleKeyDown(e: KeyboardEvent) {
        if (!(e.key in steps)) return;
        e.preventDefault();
        onchange(Math.min(Math.max(Math.round(value) + steps[e.key], min), max));
    }
</script>

<div class="relative flex h-4 items-center" style:--mark={(mark - min) / (max - min)}>
    <div class="track absolute inset-x-0 h-0.5 bg-foreground-muted"></div>
    <div class="mark absolute h-2 w-0.5 bg-foreground-muted"></div>
    <input
        type="range"
        aria-label={label}
        {value}
        {min}
        {max}
        step="any"
        class="relative size-full"
        oninput={handleInput}
        onkeydown={handleKeyDown}
    />
</div>

<style>
    div {
        --thumb: 0.75rem;
    }
    .mark {
        left: calc(var(--thumb) / 2 + (100% - var(--thumb)) * var(--mark));
        translate: -50%;
    }
    input {
        appearance: none;
        background: none;
    }
    input::-webkit-slider-thumb {
        appearance: none;
        width: var(--thumb);
        height: 0.5rem;
        background: var(--color-foreground-muted);
    }
    input:is(:hover, :active)::-webkit-slider-thumb {
        background: var(--color-foreground);
    }
    input::-moz-range-thumb {
        width: var(--thumb);
        height: 0.5rem;
        border: none;
        border-radius: 0;
        background: var(--color-foreground-muted);
    }
</style>
