import { mountModule } from '@dendro/components/ModulePage';
import { App } from './App';
import './styles/devices.css';

mountModule({ id: 'devices', title: { fr: 'Périphériques', en: 'Devices' }, Page: App });
