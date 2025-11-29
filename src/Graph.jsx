
import React, { useEffect, useRef, memo, useState } from 'react';

import './styles.css';

const GraphComponent = (props) => {
    const { processedData, styleProps } = props;
    const graphRef = useRef(null);
    const [isPlotInitialized, setIsPlotInitialized] = useState(false);

    const { tab, mapData } = styleProps;

    // (!!!) ФИКС "дерганья": ResizeObserver
    useEffect(() => {
        const graphDiv = graphRef.current;
        if (!graphDiv) return;

        let resizeTimeout;
        const debouncedResize = () => {
            clearTimeout(resizeTimeout);
            resizeTimeout = setTimeout(() => {
                if (graphRef.current && window.Plotly) {
                    window.Plotly.Plots.resize(graphRef.current);
                }
            }, 100);
        };

        const observer = new ResizeObserver(debouncedResize);
        observer.observe(graphDiv);

        // Очистка
        return () => {
            clearTimeout(resizeTimeout);
            if (graphDiv) {
                observer.unobserve(graphDiv);
            }
        };
    }, []);

    // -----------------------------------------------------------------
    // (!!!) КОЛБЭК 1: ГЕНЕРАЦИЯ (Замена 'generate_figure')
    // -----------------------------------------------------------------
    // (!!!) ФИКС ЛАГОВ (№3):
    // Этот хук теперь зависит от 'styleProps' (cell_size, opacity, labels),
    // НО 'App.jsx' вызывает Rust, ТОЛЬКО если меняется cell_size.
    // Этот 'useEffect' будет перезапускать 'newPlot', только если Rust
    // пришлет НОВЫЕ 'processedData'.
    useEffect(() => {
        if (typeof window.Plotly === 'undefined' || !processedData.regions_data || !mapData.encoded_image) {
            setIsPlotInitialized(false);
            return;
        }

        const {
            region_opacity, show_labels,
            heatmap_opacity, cell_size
        } = styleProps;

        if (processedData.error || mapData.map_error) {
            window.Plotly.purge(graphRef.current);
            setIsPlotInitialized(false);
            return;
        }

        let traces = [];
        let layout = {
            template: 'plotly_dark',
            margin: { l: 40, r: 10, t: 40, b: 40 },
            autosize: true,
            hovermode: 'closest',
            transition: {
                duration: 300,
                easing: 'cubic-in-out'
            },
            images: [{
                // (!!!) ФИКС КАРТЫ (№1):
                source: mapData.encoded_image,
                layer: 'below',
                x: 0, y: 0, sizex: 0, sizey: 0,
                opacity: 1.0, // (!!!) БЫЛО 0.6
            }],
            xaxis: { title: 'X (секции)' },
            yaxis: {
                title: 'Z (секции)',
                scaleanchor: "x",
                scaleratio: 1,
            },
        };

        try {
            if (tab === 'tab-regions' && processedData.regions_data) {
                const { players_df, sections_df, region_centers_df, heatmap_data } = processedData.regions_data;

                // --- Trace 0: Heatmap (Регионы) ---
                traces.push({
                    type: 'heatmap',
                    x: heatmap_data.x_axis,
                    y: heatmap_data.z_axis,
                    z: heatmap_data.heatmap_grid,
                    colorscale: heatmap_data.colorscale,
                    showscale: false,
                    hoverinfo: 'none',
                    opacity: region_opacity,
                    zmin: 1,
                    zmax: heatmap_data.heatmap_grid.length,
                });

                // --- Trace 1: Sections (Точки секций) ---
                traces.push({
                    type: 'scattergl',
                    mode: 'markers',
                    x: sections_df.map(s => s.x),
                    y: sections_df.map(s => s.z),
                    text: sections_df.map(s => s.label),
                    hoverinfo: 'text',
                    name: 'Секции',
                    marker: { color: '#19D3F3', size: 4, opacity: region_opacity },
                });

                // --- Trace 2: Players (Точки игроков) ---
                // (!!!) ФИКС НИКОВ (№2):
                // 'mode' теперь 'markers'.
                // 'text' и 'hoverinfo' заставят лейбл появляться при наведении.
                traces.push({
                    type: 'scattergl',
                    mode: 'markers', // (!!!) БЫЛО 'markers+text'
                    x: players_df.map(p => p.x),
                    y: players_df.map(p => p.z),
                    text: players_df.map(p => `${p.label} [${p.id}]`),
                    hoverinfo: 'text', // (!!!) Показывает 'text' при наведении
                    name: 'Игроки',
                    marker: { color: '#FF5733', size: 6 },
                });

                // --- Trace 3: Region Labels (Текст в центре) ---
                traces.push({
                    type: 'scattergl',
                    mode: 'text',
                    x: region_centers_df.map(r => r.x),
                    y: region_centers_df.map(r => r.z),
                    text: region_centers_df.map(r => r.id),
                    hoverinfo: 'none',
                    name: 'ID Регионов',
                    textfont: {
                        color: '#FFFFFF',
                        size: 10,
                    },
                    visible: show_labels,
                });

            } else if (tab === 'tab-heatmap' && processedData.heatmap_data) {
                const hm = processedData.heatmap_data;

                // --- Trace 0: Heatmap (Плотность) ---
                traces.push({
                    type: 'heatmap',
                    x: hm.x_axis,
                    y: hm.z_axis,
                    z: hm.heatmap_grid,
                    hovertext: hm.hovertext_grid,
                    hoverinfo: 'text',
                    name: 'Плотность Игроков',
                    colorscale: hm.colorscale,
                    opacity: heatmap_opacity,
                    dx: cell_size, dy: cell_size,
                    zmin: 1, zmax: hm.zmax,
                    showscale: true,
                });
            }

            window.Plotly.newPlot(graphRef.current, traces, layout, {
                staticPlot: false,
                editable: false,
                willReadFrequently: true
            });
            setIsPlotInitialized(true);

        } catch (e) {
            console.error("Ошибка генерации графика:", e);
            setIsPlotInitialized(false);
        }

        // (!!!) ФИКС ЛАГОВ (№3):
        // Генератор (newPlot) перезапускается ТОЛЬКО если
        // 1. Изменились данные из Rust (processedData)
        // 2. Сменилась вкладка (tab)
        // 3. Загрузилась карта (mapData.encoded_image)
    }, [processedData, tab, mapData.encoded_image]);


    // -----------------------------------------------------------------
    // (!!!) КОЛБЭК 2: СТИЛИЗАЦИЯ (Clientside)
    // -----------------------------------------------------------------
    // (!!!) ФИКС ЛАГОВ (№3):
    // Этот хук (restyle/relayout) запускается НА КАЖДОЕ
    // изменение 'styleProps' (ползунки, чекбоксы).
    // Это БЫСТРО, потому что не вызывает Rust.
    useEffect(() => {
        if (!isPlotInitialized || typeof window.Plotly === 'undefined') {
            return;
        }

        const {
            map_x_min, map_x_max, map_z_min, map_z_max,
            screen_x_offset, screen_z_offset, region_opacity, show_labels,
            heatmap_x_offset, heatmap_z_offset, heatmap_opacity
        } = styleProps;

        const graphDiv = graphRef.current;

        if (tab === 'tab-regions') {
            const final_x_min = map_x_min + screen_x_offset;
            const final_x_max = map_x_max + screen_x_offset;
            const final_z_min = map_z_min + screen_z_offset;
            const final_z_max = map_z_max + screen_z_offset;

            // (!!!) ФИКС КАРТЫ (№1): 'source' здесь больше нет
            window.Plotly.relayout(graphDiv, {
                'xaxis.range': [final_x_min, final_x_max],
                'yaxis.range': [final_z_min, final_z_max],
                'images[0].x': final_x_min,
                'images[0].y': final_z_max,
                'images[0].sizex': final_x_max - final_x_min,
                'images[0].sizey': final_z_max - final_z_min,
            });

            window.Plotly.restyle(graphDiv, { 'opacity': [region_opacity] }, [0]);
            window.Plotly.restyle(graphDiv, { 'marker.opacity': [region_opacity] }, [1]);
            window.Plotly.restyle(graphDiv, { 'visible': [show_labels] }, [3]);

        } else if (tab === 'tab-heatmap') {
            const final_x_min = map_x_min + heatmap_x_offset;
            const final_x_max = map_x_max + heatmap_x_offset;
            const final_z_min = map_z_min + heatmap_z_offset;
            const final_z_max = map_z_max + heatmap_z_offset;

            window.Plotly.relayout(graphDiv, {
                'xaxis.range': [final_x_min, final_x_max],
                'yaxis.range': [final_z_min, final_z_max],
                'images[0].x': final_x_min,
                'images[0].y': final_z_max,
                'images[0].sizex': final_x_max - final_x_min,
                'images[0].sizey': final_z_max - final_z_min,
            });

            window.Plotly.restyle(graphDiv, { 'opacity': [heatmap_opacity] }, [0]);
        }

    }, [styleProps, tab, isPlotInitialized]);

    // 'ref' сообщает React, куда рисовать Plotly
    return <div id="main-graph" ref={graphRef} style={{ width: '100%', height: '100%' }} />;
};

export default memo(GraphComponent);

