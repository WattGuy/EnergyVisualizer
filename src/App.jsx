import React, { useState, useEffect, useCallback, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';

import Graph from './Graph'; 
import './styles.css'; 

function App() {
  const [configDir, setConfigDir] = useState('');
  const [screenFile, setScreenFile] = useState('');
  const [mapFile, setMapFile] = useState('');

  // (!!!) ФИКС БАГА "гонки состояний"
  const [isConfigLoaded, setIsConfigLoaded] = useState(false); 

  const [mapData, setMapData] = useState({ encoded_image: null, map_error: null });
  
  const [processedData, setProcessedData] = useState({ error: null });
  const [isLoading, setIsLoading] = useState(true);

  const [activeTab, setActiveTab] = useState('tab-regions');
  
  const [settings, setSettings] = useState({
    map_x_min: -80, map_x_max: 80,
    map_z_min: -40, map_z_max: 40,
    screen_x_offset: 0, screen_z_offset: 2.25,
    region_opacity: 0.5, show_labels: true,
    heatmap_x_offset: 0, heatmap_z_offset: 1.25,
    heatmap_opacity: 0.7, cell_size: 2,
  });

  // ---
  // (2) Обработчики событий
  // ---

  const handleSettingChange = (key, value, isNumeric = false, isCheckbox = false) => {
    let finalValue = isCheckbox ? value.target.checked : value.target.value;
    if (isNumeric) {
      finalValue = parseFloat(finalValue) || 0;
    }
    setSettings(prev => ({ ...prev, [key]: finalValue }));
  };

  const handleFileChange = async (e) => {
    const file = e.target.files[0];
    if (!file) return;

    const reader = new FileReader();
    reader.onload = async (event) => {
      const contentsBase64 = event.target.result.split(',')[1];
      try {
        const new_path = await invoke('save_file_async', { 
            configDir, 
            contentsBase64: contentsBase64 
        });
        setScreenFile(new_path); 
        // (!!!) Файл изменился, надо перезагрузить конфиг
        setIsConfigLoaded(false); 
        fetchConfig(); // Перезагружаем конфиг

      } catch (error) {
        setProcessedData({ error: `Ошибка сохранения: ${error}` });
      }
    };
    reader.readAsDataURL(file);
  };
  
  const handleMapChange = async (e) => {
    const newMapFile = e.target.value;
    setMapFile(newMapFile);
    
    setIsLoading(true);
    try {
      const data = await invoke('load_map_as_base64_async', { mapPath: newMapFile });
      setMapData(data);
      // (!!!) 'loadAndProcessData' среагирует на изменение 'mapData'
    } catch (error) {
      //setProcessedData({ error: `Ошибка загрузки карты: ${error}` });
      //setIsLoading(false);
    }
  };

  // ---
  // (3) Жизненный цикл (useEffect)
  // ---

  // (!!!) Загрузчик конфига
  const fetchConfig = useCallback(async () => {
    console.log("[App] Запуск 'fetchConfig'...");
    setIsLoading(true);
    setProcessedData({ error: null }); // Сбрасываем старые ошибки
    try {
      const [initScreenFile, initMapFile] = await invoke('get_initial_config');
      // (!!!) ИСПРАВЛЕНИЕ: Проверяем, что строка не пустая, прежде чем делать substring
      if (initScreenFile && initScreenFile.includes('/')) {
        setConfigDir(initScreenFile.substring(0, initScreenFile.lastIndexOf('/')));
      }
      setScreenFile(initScreenFile);
      setMapFile(initMapFile);
      
      const data = await invoke('load_map_as_base64_async', { mapPath: initMapFile });
      setMapData(data);

      setIsConfigLoaded(true); // (!!!) Конфиг готов!

    } catch (error) {
      setProcessedData({ error: `Ошибка загрузки конфига: ${error}` });
      setIsLoading(false);
    }
  }, []); // (!!!) Убрана зависимость 'setConfigDir'

  // (Запускается 1 раз при старте)
  useEffect(() => {
    fetchConfig();
  }, [fetchConfig]);

  // (!!!) Обработчик данных
  // (!!!) ИСПРАВЛЕНИЕ ЛАГОВ (№3):
  // Мы "деструктурируем" settings ЗДЕСЬ, чтобы 'useCallback'
  // зависел только от переменных, нужных Rust, а не от всего 'settings'
  const { 
    cell_size, map_x_min, map_x_max, map_z_min, map_z_max 
  } = settings;

  const loadAndProcessData = useCallback(async () => {
    // (!!!) ФИКС БАГА: Ждем, пока конфиг (screenFile) будет загружен
    if (!isConfigLoaded || !screenFile) {
      console.log("[App] Пропуск 'loadAndProcessData', конфиг не готов...");
      return; // Просто выходим, не показывая ошибку
    }

    // (!!!) Ждем, пока карта (mapData) будет загружена
    /*if (!mapData.encoded_image && !mapData.map_error) {
      console.log("[App] Пропуск 'loadAndProcessData', карта не готова...");
      return; // Просто выходим
    }

     */
    // (!!!) Если карта не загрузилась, показываем ошибку карты
    // if (mapData.map_error) {
    //   setProcessedData({ error: mapData.map_error });
    //   setIsLoading(false);
    //   return;
    // }

    console.log("[App] Запуск 'loadAndProcessData'...");
    setIsLoading(true);
    try {
      const data = await invoke('load_and_process_data_async', {
        screenFile,
        cellSize: cell_size,     // (!!!) Используем 'cell_size'
        mapXMin: map_x_min,      // (!!!) ...
        mapXMax: map_x_max,      // (!!!) ...
        mapZMin: map_z_min,      // (!!!) ...
        mapZMax: map_z_max,      // (!!!) ...
      });
      setProcessedData(data);
    } catch (error) {
      setProcessedData({ error: `Критическая ошибка Rust: ${error}` });
    }
    setIsLoading(false);
  }, [
      isConfigLoaded, 
      screenFile, 
      mapData, // (!!!) Зависим от карты
      // (!!!) ФИКС ЛАГОВ (№3): 'loadAndProcessData' теперь
      // перезапускается, ТОЛЬКО если изменятся эти 5 переменных
      cell_size, 
      map_x_min, 
      map_x_max, 
      map_z_min, 
      map_z_max
  ]);

  // (Запускается, когда конфиг готов или триггеры меняются)
  useEffect(() => {
    loadAndProcessData();
  }, [loadAndProcessData]);

  console.log("" + mapData.encoded_image)
  console.log("" + mapData.map_error)

  // (!!!) Пропсы для 'Graph'
  const styleProps = useMemo(() => ({
    tab: activeTab,
    mapData: mapData,
    // (!!!) ФИКС ЛАГОВ (№3):
    // Передаем 'settings' целиком. 'Graph.jsx' будет
    // использовать 'useMemo' или 'useEffect' для разделения
    // "тяжелых" и "легких" обновлений.
    ...settings // Передаем все настройки
  }), [activeTab, mapData, settings]);

  // ---
  // (4) Рендеринг (Return)
  // ---
  return (
    <div className="container">
      <div className="sidebar">
        <h2>Настройки</h2>
        
        <h4 className="sidebar-header">Файлы</h4>
        <label className="label">Снимок регионов (screen.yml)</label>
        <div className="upload-box">
          <input type="file" id="file-upload" accept=".yml,.yaml" onChange={handleFileChange} style={{display: 'none'}} />
          <label htmlFor="file-upload" style={{cursor: 'pointer', color: '#00aaff'}}>
             {screenFile ? `Текущий: ${screenFile.split(/[\\/]/).pop()}` : "Нажмите для выбора .yml"}
          </label>
        </div>
        
        <label className="label">Изображение карты (map.png)</label>
        <input 
          id="map-input" 
          type="text" 
          className="sidebar-input" 
          value={mapFile}
          onChange={handleMapChange} 
        />

        <h4 className="sidebar-header">Размер карты (секции)</h4>
        <label className="label">X (Min / Max)</label>
        <div className="duo-container">
          <input id="map-x-min-input" value={settings.map_x_min} onChange={v => handleSettingChange('map_x_min', v, true)} type="number" className="sidebar-input duo-left" />
          <input id="map-x-max-input" value={settings.map_x_max} onChange={v => handleSettingChange('map_x_max', v, true)} type="number" className="sidebar-input duo-right" />
        </div>
        <label className="label">Z (Min / Max)</label>
        <div className="duo-container">
          <input id="map-z-min-input" value={settings.map_z_min} onChange={v => handleSettingChange('map_z_min', v, true)} type="number" className="sidebar-input duo-left" />
          <input id="map-z-max-input" value={settings.map_z_max} onChange={v => handleSettingChange('map_z_max', v, true)} type="number" className="sidebar-input duo-right" />
        </div>
        
        <h4 className="sidebar-header">Настройки "Карта регионов"</h4>
        <label className="label">Отступ по X</label>
        <input id='screen-x-offset-input' value={settings.screen_x_offset} onChange={v => handleSettingChange('screen_x_offset', v, true)} type='number' step={0.25} className="sidebar-input" />
        <label className="label">Отступ по Z</label>
        <input id='screen-z-offset-input' value={settings.screen_z_offset} onChange={v => handleSettingChange('screen_z_offset', v, true)} type='number' step={0.25} className="sidebar-input" />

        <label className="label">Прозрачность регионов (0.0 - 1.0)</label>
         <input 
           type="range" min="0" max="1" step="0.05" 
           id="region-opacity-slider"
           value={settings.region_opacity}
           onChange={v => handleSettingChange('region_opacity', v, true)}
           className="sidebar-slider"
        />
        
        <div style={{marginTop: '10px'}}>
          <input 
            type="checkbox" id="show-labels-check"
            checked={settings.show_labels}
            onChange={v => handleSettingChange('show_labels', v, false, true)}
          />
          <label htmlFor="show-labels-check" className="label" style={{display: 'inline-block', marginLeft: '5px', marginTop: 0}}> Показывать ID регионов</label>
        </div>
        
        <h4 className="sidebar-header">Настройки "Тепловая карта"</h4>
        <label className="label">Отступ по X</label>
        <input id='heatmap-x-offset-input' value={settings.heatmap_x_offset} onChange={v => handleSettingChange('heatmap_x_offset', v, true)} type='number' step={0.25} className="sidebar-input" />
        <label className="label">Отступ по Z</label>
        <input id='heatmap-z-offset-input' value={settings.heatmap_z_offset} onChange={v => handleSettingChange('heatmap_z_offset', v, true)} type='number' step={0.25} className="sidebar-input" />

        <label className="label">Прозрачность (0.0 - 1.0)</label>
         <input 
           type="range" min="0" max="1" step="0.05" 
           id="heatmap-opacity-slider"
           value={settings.heatmap_opacity}
           onChange={v => handleSettingChange('heatmap_opacity', v, true)}
           className="sidebar-slider"
        />

         <label className="label">Размер ячейки (группировка)</label>
         <input 
           id="cell-size-input" 
           value={settings.cell_size} 
           onChange={v => handleSettingChange('cell_size', v, true)} 
           type="number" min="1" step="1" className="sidebar-input"
        />

      </div>
      
      <div className="content">
        <div className="tabs-container">
          <button 
            className={`tab-type ${activeTab === 'tab-regions' ? 'tab-type-selected' : ''}`}
            onClick={() => setActiveTab('tab-regions')}
          >
            Карта регионов
          </button>
          <button 
            className={`tab-type ${activeTab === 'tab-heatmap' ? 'tab-type-selected' : ''}`}
            onClick={() => setActiveTab('tab-heatmap')}
          >
            Тепловая карта
          </button>
        </div>
        
        <div id="loading-graph">
          
          {isLoading && (
            <div className="loading-overlay">
              <div className="loading-spinner"></div>
            </div>
          )}
          
          {processedData.error && (
             <div className="error-overlay">
               <h3>Произошла ошибка:</h3>
               <pre>{processedData.error}</pre>
             </div>
          )}

          <Graph 
            processedData={processedData} 
            styleProps={styleProps} 
          />
        </div>
      </div>
    </div>
  );
}

export default App;

