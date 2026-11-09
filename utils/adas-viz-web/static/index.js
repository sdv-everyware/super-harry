import init, { WebDemo } from '../pkg/demo_web.js';

async function run() {
    await init();

    const canvas = document.getElementById('canvas');
    const loading = document.getElementById('loading');
    const controls = document.getElementById('controls');
    const btnPlayPause = document.getElementById('play-pause');
    const timeSlider = document.getElementById('time-slider');
    const timeDisplay = document.getElementById('time-display');

    // Adjust canvas resolution
    canvas.width = window.innerWidth * window.devicePixelRatio;
    canvas.height = window.innerHeight * window.devicePixelRatio;

    try {
        const originalTexImage2D = WebGL2RenderingContext.prototype.texImage2D;
        WebGL2RenderingContext.prototype.texImage2D = function(...args) {
            try {
                return originalTexImage2D.apply(this, args);
            } catch (e) {
                console.error("texImage2D error:", e, "args:", args);
                throw e;
            }
        };

        // Assets are in /resources/run/road_scene/
        const demo = await WebDemo.new('canvas', '/resources/run/road_scene');
        window.demo = demo; // Expose for testing

        // We render once initially
        demo.render(0.0);

        loading.style.display = 'none';
        controls.style.display = 'flex';

        let paused = false;
        let scrubTime = 0.0;

        btnPlayPause.addEventListener('click', () => {
            paused = !paused;
            btnPlayPause.innerText = paused ? "Play" : "Pause";
            demo.set_paused(paused);
        });

        timeSlider.addEventListener('input', (e) => {
            const t = parseFloat(e.target.value);
            scrubTime = t;
            demo.set_time(t);
        });

        function render(time) {
            // we must pass the high resolution timestamp (time / 1000.0) from requestAnimationFrame
            // to demo.render to drive smooth continuous animations (springs/fades).
            // However, we no longer assume the simulated vehicle time is exactly time / 1000.0.
            const timeS = time / 1000.0;
            const simulatedTime = demo.render(timeS);

            // Only update slider if we are not actively scrubbing to prevent jank
            if (document.activeElement !== timeSlider) {
                const displayVal = (simulatedTime % 100);
                timeSlider.value = displayVal;
                timeDisplay.innerText = displayVal.toFixed(2).padStart(5, '0') + "s";
            } else {
                timeDisplay.innerText = scrubTime.toFixed(2).padStart(5, '0') + "s";
            }

            requestAnimationFrame(render);
        }
        requestAnimationFrame(render);

        window.addEventListener('resize', () => {
            canvas.width = window.innerWidth * window.devicePixelRatio;
            canvas.height = window.innerHeight * window.devicePixelRatio;
        });
    } catch (e) {
        loading.innerText = 'Error: ' + e;
        console.error(e);
    }
}

run();
