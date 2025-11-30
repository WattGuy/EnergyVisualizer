import React, { useEffect, useRef, memo, useState } from 'react';
import 'plotly.js-dist-min';
import './styles.css';

const GraphComponent = (props) => {
    const { processedData, styleProps } = props;
    const graphRef = useRef(null);

    // Флаг инициализации, чтобы не пересоздавать график зря
    const isInitializedRef = useRef(false);

    const { mapData } = styleProps;

    const getFinalCoords = () => {
        const { map_x_min, map_x_max, map_z_min, map_z_max, screen_x_offset, screen_z_offset } = styleProps;
        return {
            final_x_min: map_x_min + screen_x_offset,
            final_x_max: map_x_max + screen_x_offset,
            final_z_min: map_z_min + screen_z_offset,
            final_z_max: map_z_max + screen_z_offset
        };
    };

    useEffect(() => {
        // Если данных нет, выходим
        if (!processedData.regions_data) return;

        // Если график уже инициализирован и данные те же - выходим (защита от React StrictMode)
        // Но нам нужно обновлять график при смене данных.
        // Plotly.react сам умный и делает diff, но двойной вызов useEffect все равно происходит.

        const { region_opacity, show_labels, driver_radius, colorize_drivers } = styleProps;
        const { players_df, region_centers_df, heatmap_data } = processedData.regions_data;
        const { final_x_min, final_x_max, final_z_min, final_z_max } = getFinalCoords();

        let traces = [];
        let layout = {
            template: 'plotly_dark',
            margin: { l: 30, r: 10, t: 30, b: 30 },
            autosize: true,
            paper_bgcolor: '#1e1e1e',
            plot_bgcolor: '#1e1e1e',
            uirevision: 'constant_camera', // Сохраняем зум
            images: mapData.encoded_image ? [{
                source: mapData.encoded_image,
                xref: "x", yref: "y", layer: 'below',
                x: final_x_min, y: final_z_max,
                sizex: final_x_max - final_x_min,
                sizey: final_z_max - final_z_min,
                sizing: "stretch", opacity: 1.0,
            }] : [],
            xaxis: { scaleanchor: "y", scaleratio: 1, gridcolor: '#444' },
            yaxis: { gridcolor: '#444' },
            showlegend: false,
            hovermode: 'closest'
        };

        // 1. ХИТМАП РЕГИОНОВ (ОСНОВА)
        traces.push({
            type: 'heatmap',
            x: heatmap_data.x_axis, y: heatmap_data.z_axis, z: heatmap_data.heatmap_grid,
            hovertext: heatmap_data.hovertext_grid, hoverinfo: 'text',
            colorscale: heatmap_data.colorscale,
            showscale: false, opacity: region_opacity,
            zsmooth: false, xgap: 1, ygap: 1, // Четкая сетка
            zmin: 0, zmax: heatmap_data.zmax
        });

        // --- ГЕНЕРАЦИЯ СЛОЕВ ВОДИТЕЛЕЙ (КАК HEATMAP) ---
        if (players_df && players_df.length > 0) {
            const drivers = players_df.filter(p => p.driver);
            const passengers = players_df.filter(p => !p.driver);

            const width = heatmap_data.x_axis.length;
            const height = heatmap_data.z_axis.length;
            const minX = heatmap_data.x_axis[0];
            const minZ = heatmap_data.z_axis[0];
            const step = heatmap_data.x_axis.length > 1 ? (heatmap_data.x_axis[1] - heatmap_data.x_axis[0]) : 1;

            // СЛОЙ 2: БУФЕР (Оранжевый полупрозрачный)
            if (drivers.length > 0 && driver_radius > 0) {
                const bX = [], bY = [], bZ = [];
                const visited = new Set();

                drivers.forEach(p => {
                    const cx = Math.round(p.x); const cz = Math.round(p.z);
                    const r = driver_radius; const r2 = r * r;
                    // Сканируем только локальный квадрат
                    for (let dx = -r; dx <= r; dx+=step) {
                        for (let dz = -r; dz <= r; dz+=step) {
                            if (dx*dx + dz*dz <= r2) {
                                const gx = cx + dx;
                                const gz = cz + dz;
                                const key = `${gx},${gz}`;
                                if (!visited.has(key)) {
                                    visited.add(key);
                                    bX.push(gx); bY.push(gz); bZ.push(1);
                                }
                            }
                        }
                    }
                });

                if (bX.length > 0) {
                    traces.push({
                        type: 'heatmap',
                        x: bX, y: bY, z: bZ,
                        colorscale: [[0, 'rgba(0,0,0,0)'], [1, 'rgba(255, 140, 0, 0.3)']], // Прозрачный оранжевый
                        showscale: false, hoverinfo: 'none',
                        xgap: 1, ygap: 1, zsmooth: false,
                        name: 'Buffer'
                    });
                }
            }

            // СЛОЙ 3: ВОДИТЕЛИ (Яркий оранжевый квадрат)
            if (drivers.length > 0) {
                const dX = drivers.map(p => Math.round(p.x));
                const dY = drivers.map(p => Math.round(p.z));
                const dZ = new Array(drivers.length).fill(1);

                const drvColor = colorize_drivers ? 'rgba(255, 165, 0, 1)' : 'rgba(255, 255, 255, 1)';

                traces.push({
                    type: 'heatmap',
                    x: dX, y: dY, z: dZ,
                    colorscale: [[0, 'rgba(0,0,0,0)'], [1, drvColor]], // Полный цвет
                    showscale: false,
                    hoverinfo: 'text', hovertext: drivers.map(p => `<b>${p.label}</b> (Driver)`),
                    xgap: 1, ygap: 1, zsmooth: false,
                    name: 'Drivers'
                });
            }

            // СЛОЙ 4: ПАССАЖИРЫ (Точки, т.к. они мелкие и их много)
            if (passengers.length > 0) {
                traces.push({
                    type: 'scattergl', mode: 'markers',
                    x: passengers.map(p => p.x), y: passengers.map(p => p.z),
                    text: passengers.map(p => `<b>${p.label}</b>`),
                    hoverinfo: 'text', name: 'Players',
                    marker: { color: '#FFFFFF', size: 6, line: { color: '#000', width: 1 } }
                });
            }
        }

        // 5. ТЕКСТ
        if (show_labels) {
            const counts = {};
            players_df.forEach(p => { counts[p.id] = (counts[p.id] || 0) + 1; });
            traces.push({
                type: 'scattergl', mode: 'text',
                x: region_centers_df.map(r => r.x), y: region_centers_df.map(r => r.z),
                text: region_centers_df.map(r => r.id),
                hovertext: region_centers_df.map(r => `ID: ${r.id}<br>Players: ${counts[r.id] || 0}`),
                hoverinfo: 'text',
                textfont: { color: '#FFFFFF', size: 12, weight: 900, shadow: '1px 1px 1px black' },
                showlegend: false
            });
        }

        // Используем Plotly.react - это самый быстрый метод обновления
        window.Plotly.react(graphRef.current, traces, layout, { responsive: true });

        isInitializedRef.current = true;

    }, [processedData, mapData.encoded_image, styleProps]);

    // Быстрое обновление (Layout/Opacity)
    useEffect(() => {
        if (!isInitializedRef.current || !graphRef.current) return;
        const { region_opacity } = styleProps;
        const { final_x_min, final_x_max, final_z_min, final_z_max } = getFinalCoords();

        window.Plotly.relayout(graphRef.current, {
            'images[0].x': final_x_min, 'images[0].y': final_z_max,
            'images[0].sizex': final_x_max - final_x_min, 'images[0].sizey': final_z_max - final_z_min,
            // Обновляем оси тоже, чтобы картинка не уезжала
            'xaxis.range': [final_x_min, final_x_max],
            'yaxis.range': [final_z_min, final_z_max]
        });

        // Обновляем прозрачность фона (Trace 0)
        window.Plotly.restyle(graphRef.current, { 'opacity': [region_opacity] }, [0]);

    }, [styleProps, isInitializedRef.current]);

    return <div ref={graphRef} style={{ width: '100%', height: '100%' }} />;
};

export default memo(GraphComponent);