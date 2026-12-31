<script lang="ts">
    import { TriangleAlert } from "@lucide/svelte";
    import { MAX_ZOOM, MIN_ZOOM } from "@/lib/consts";
    import { findIssues, issueNames, signalColor } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { zoomScale, zoomTo } from "@/lib/zoom";
    import Slider from "../fields/Slider.svelte";
    import Settings from "./Settings.svelte";
</script>

<footer class="flex h-6 shrink-0 items-center border-t bg-panel-light px-4 text-xs">
    <Settings />
    <div role="status" class="ml-6 flex gap-4">
        {#each findIssues(editor.meshes) as issue (issue)}
            <span class="flex items-center gap-1.5">
                <TriangleAlert class="size-4" color={signalColor({ value: "", issue })} />
                {issueNames[issue]}
            </span>
        {/each}
    </div>
    <div class="ml-auto w-52">
        <Slider
            label="Zoom"
            value={editor.zoomLevel}
            min={MIN_ZOOM}
            max={MAX_ZOOM}
            mark={0}
            onchange={(level) => zoomTo(level)}
        />
    </div>
    <span class="w-12 text-right text-foreground-muted tabular-nums">
        {(zoomScale(editor.zoomLevel) * 100).toFixed(0)}%
    </span>
</footer>
