import { mountModule } from '@dendro/components/ModulePage';
import { App } from './App';
import './styles/pc.css';

mountModule({ id: 'pc', title: { fr: 'Mon PC', en: 'My PC' }, Page: App });
