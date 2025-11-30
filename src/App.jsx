import React, { useState, useEffect, useCallback, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import Graph from './Graph';
import './styles.css';

function App() {
  const [screenFile, setScreenFile] = useState('');
  const [mapFile, setMapFile] = useState('');
  const [mapData, setMapData] = useState({ encoded_image: null });
  const [processedData, setProcessedData] = useState({ error: null });
  const [isLoading, setIsLoading] = useState(false);
  const [activeTab, setActiveTab] = useState('tab-regions');

  const [localSettings, setLocalSettings] = useState({
    map_x_min: -80, map_x_max: 80,
    map_z_min: -40, map_z_max: 40,
    screen_x_offset: 0, screen_z_offset: 2.25,
    region_opacity: 0.6, show_labels: true,
    heatmap_x_offset: 0, heatmap_z_offset: 0,
    heatmap_opacity: 0.7, cell_size: 1,
    driver_radius: 11,
    colorize_drivers: true,
  });

  const [activeSettings, setActiveSettings] = useState(localSettings);
  const [isDirty, setIsDirty] = useState(false);
  const [loadedCellSize, setLoadedCellSize] = useState(null);

  const handleSettingChange = (key, value, isNumeric = false, isCheckbox = false) => {
    let finalValue = isCheckbox ? value.target.checked : value.target.value;
    if (isNumeric) finalValue = parseFloat(finalValue) || 0;
    setLocalSettings(prev => ({ ...prev, [key]: finalValue }));
    setIsDirty(true);
  };

  const handleApplyClick = () => {
    setActiveSettings(localSettings);
    setIsDirty(false);
    if (localSettings.cell_size !== loadedCellSize || !processedData.regions_data) {
      loadData(localSettings.cell_size);
    }
  };

  const handleFileChange = async (e) => {
    const file = e.target.files[0];
    if (!file) return;
    setIsLoading(true);
    const reader = new FileReader();
    reader.onload = async (event) => {
      const contentsBase64 = event.target.result.split(',')[1];
      try {
        const path = await invoke('save_file_async', { configDir: '', contentsBase64 });
        setScreenFile(path);
        loadData(localSettings.cell_size, path);
      } catch (err) { setProcessedData({ error: `Save Err: ${err}` }); setIsLoading(false); }
    };
    reader.readAsDataURL(file);
  };

  const handleMapChange = (e) => {
    const path = e.target.value;
    setMapFile(path);
    invoke('load_map_as_base64_async', { mapPath: path }).then(setMapData).catch(()=>{});
  };

  const loadData = useCallback(async (cellSize, fileOverride = null) => {
    const fileToLoad = fileOverride || screenFile;
    if (!fileToLoad) return;
    setIsLoading(true);
    try {
      const data = await invoke('load_and_process_data_async', { screenFile: fileToLoad, cellSize });
      setProcessedData(data);
      setLoadedCellSize(cellSize);

      if (fileOverride && data.regions_data && data.regions_data.bounds) {
        const b = data.regions_data.bounds;
        const newSets = {
          ...localSettings,
          map_x_min: b.min_x, map_x_max: b.max_x,
          map_z_min: b.min_z, map_z_max: b.max_z
        };
        setLocalSettings(newSets);
        setActiveSettings(newSets);
      }
    } catch (e) { setProcessedData({ error: `Load Err: ${e}` }); }
    setIsLoading(false);
  }, [screenFile, localSettings]);

  useEffect(() => {
    invoke('get_initial_config').then(([s, m]) => {
      if(s) { setScreenFile(s); loadData(localSettings.cell_size, s); }
      if(m) { setMapFile(m); invoke('load_map_as_base64_async', { mapPath: m }).then(setMapData); }
    }).catch(()=>{});
  }, []);

  const stats = useMemo(() => {
    if (!processedData.regions_data) return "Нет данных";
    const total = processedData.regions_data.players_df.length;
    const drivers = processedData.regions_data.players_df.filter(p => p.driver).length;
    return `Игроков: ${total} (Вод: ${drivers})`;
  }, [processedData]);

  const isBtnActive = isDirty || !processedData.regions_data;

  // ВАЖНО: graphProps создается ТОЛЬКО когда меняется activeSettings
  // Движение ползунков меняет localSettings -> этот useMemo НЕ срабатывает -> Graph НЕ рендерится.
  const graphProps = useMemo(() => ({
    tab: activeTab,
    mapData,
    ...activeSettings // <-- Используем ACTIVE, а не local
  }), [activeTab, mapData, activeSettings]);

  return (
      <div className="container">
        <button
            onClick={handleApplyClick}
            className={`floating-update-btn ${isBtnActive ? 'active' : ''}`}
            disabled={isLoading}
        >
          {isLoading ? "..." : "↻ Обновить"}
        </button>

        <div className="sidebar">
          <h2>Visualizer</h2>
          <div className="upload-box">
            <input type="file" id="f" onChange={handleFileChange} style={{display:'none'}} />
            <label htmlFor="f" className="label btn">Загрузить YAML</label>
            <div style={{fontSize: '11px', color: '#888', marginTop: 5, textAlign: 'center'}}>
              {screenFile ? screenFile.split(/[\\/]/).pop() : "Файл не выбран"}
            </div>
          </div>

          <div style={{background: '#222', padding: 8, borderRadius: 6, margin: '10px 0', fontSize: '11px', border: '1px solid #444'}}>
            <div style={{color: '#0f0'}}>{stats}</div>
          </div>

          <label className="label">Карта (фон)</label>
          <input className="sidebar-input" value={mapFile} onChange={handleMapChange} />

          <h4 className="sidebar-header">Координаты Картинки</h4>
          <div className="duo-container">
            <input type="number" step="0.1" value={localSettings.map_x_min} onChange={v => handleSettingChange('map_x_min', v, true)} className="sidebar-input duo-left" placeholder="Min X"/>
            <input type="number" step="0.1" value={localSettings.map_x_max} onChange={v => handleSettingChange('map_x_max', v, true)} className="sidebar-input duo-right" placeholder="Max X"/>
          </div>
          <div className="duo-container">
            <input type="number" step="0.1" value={localSettings.map_z_min} onChange={v => handleSettingChange('map_z_min', v, true)} className="sidebar-input duo-left" placeholder="Min Z"/>
            <input type="number" step="0.1" value={localSettings.map_z_max} onChange={v => handleSettingChange('map_z_max', v, true)} className="sidebar-input duo-right" placeholder="Max Z"/>
          </div>

          <h4 className="sidebar-header" style={{marginTop: 15}}>Смещение</h4>
          <div className="duo-container">
            <input type="number" step="0.1" value={localSettings.screen_x_offset} onChange={v => handleSettingChange('screen_x_offset', v, true)} className="sidebar-input duo-left" />
            <input type="number" step="0.1" value={localSettings.screen_z_offset} onChange={v => handleSettingChange('screen_z_offset', v, true)} className="sidebar-input duo-right" />
          </div>

          <h4 className="sidebar-header" style={{marginTop: 15}}>Вид</h4>

          <div style={{marginBottom: '5px'}}>
            <input type="checkbox" checked={localSettings.colorize_drivers} onChange={e => handleSettingChange('colorize_drivers', e, false, true)} />
            <span style={{color:'white', marginLeft:5}}>Раскраска водителей</span>
          </div>

          <label className="label">Радиус водителя</label>
          <input type="number" value={localSettings.driver_radius} onChange={v => handleSettingChange('driver_radius', v, true)} className="sidebar-input" />

          <label className="label">Прозрачность сетки</label>
          <input type="range" min="0" max="1" step="0.05" value={localSettings.region_opacity}
                 onChange={e => handleSettingChange('region_opacity', e, true)}
                 className="sidebar-slider" />

          <div style={{marginTop: 10}}>
            <input type="checkbox" checked={localSettings.show_labels} onChange={e => handleSettingChange('show_labels', e, false, true)} />
            <span style={{color:'white', marginLeft:5}}>ID Регионов</span>
          </div>
        </div>

        <div className="content">
          <div id="loading-graph">
            {isLoading && <div className="loading-overlay"><div className="loading-spinner"></div></div>}
            {processedData.error && <div className="error-overlay">{processedData.error}</div>}
            <Graph processedData={processedData} styleProps={graphProps} />
          </div>
        </div>
      </div>
  );
}
export default App;